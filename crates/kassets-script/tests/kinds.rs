//! What a script says its model is, what is said when it is not, and whether it is of use alone.

mod common;

use kassets_core::FindingKind;
use kassets_core::made_of::ModelKind;
use kassets_core::report::Finding;
use kassets_script::api::{FUNCTIONS, Kind};
use kassets_script::{Made, ScriptErrorKind};

use common::{Project, assert_error};

/// A wheel, which draws.
const WHEEL: &str = "\
return ka.model({ version = 1, kind = 'asset', make = function()
	return ka.part('wheel', { ka.box(0.1, 0.3, 0.3) })
end })
";

/// Gives a part for whoever asks: it is no model.
const LEGS: &str = "\
return function()
	return ka.part('leg', { ka.box(0.05, 0.5, 0.05) })
end
";

/// A trolley whose `ka.model` is on its fifth line, says `kind`, and holds `things`. `one` is a wheel,
/// `handle` a model that stays in the script, and `leg` what a helper gives.
fn trolley(kind: &str, things: &str) -> Made {
    let trolley = format!(
        "\
local wheel = require('./wheel.kasset')
local leg = require('./legs')
local handle = ka.model({{ version = 1, make = function()
	return ka.part('handle', {{ ka.box(0.5, 0.05, 0.05) }}) end }})
return ka.model({{
	version = 1,
	kind = {kind},
	make = function()
		local one = wheel:make()
		return ka.part('trolley', {{ {things} }})
	end,
}})
"
    );
    let project = Project::new(&[
        ("trolley.kasset", &trolley),
        ("wheel.kasset", WHEEL),
        ("legs.luau", LEGS),
    ]);
    project
        .model("trolley.kasset")
        .unwrap_or_else(|error| panic!("{error}"))
}

/// The one thing that is said, which is about the kind.
#[track_caller]
fn wrong(made: &Made) -> &Finding {
    let findings = &made.reading.findings;
    assert_eq!(findings.len(), 1, "{findings:#?}");
    let finding = &findings[0];
    assert_eq!(finding.kind, FindingKind::WrongKind);
    assert!(finding.kind.is_error());
    // On the line of ka.model.
    assert_eq!(finding.place, "trolley.kasset:5");
    finding
}

#[test]
fn what_an_assembly_draws_is_outside_every_occurrence() {
    let made = trolley(
        "'assembly'",
        "ka.box(1, 0.05, 0.6), ka.part('deck', { ka.box(1, 0.05, 0.6) }), one:named('wheel_1')",
    );
    assert_eq!(made.kind, Some(ModelKind::Assembly));
    let finding = wrong(&made);
    let what = "the model is said to be an assembly, and draws 2 parts itself, \"trolley\" first: \
                an assembly places models and draws nothing";
    assert_eq!(finding.what, what);
    assert_eq!(finding.object.as_deref(), Some("trolley"));

    // What a helper drew is of the script itself.
    let made = trolley("'assembly'", "leg(), one:named('wheel_1')");
    let finding = wrong(&made);
    assert!(
        finding.what.contains("1 part itself, \"trolley/leg\":"),
        "{}",
        finding.what
    );

    // What the models draw is theirs: one that only places them, in groups or not, is right.
    let things = "ka.part('wheels', { one:named('wheel_1'), one:move(1, 0, 0):named('wheel_2') }), \
                  handle:make()";
    let made = trolley("'assembly'", things);
    assert_eq!(made.reading.findings, []);
}

#[test]
fn an_asset_that_places_another_is_an_error() {
    let things = "ka.part('deck', { ka.box(1, 0.05, 0.6) }), ka.part('wheels', { one:named('wheel_1') }), \
                  one:move(1, 0, 0):named('wheel_2'), handle:make()";
    let made = trolley("'asset'", things);
    assert_eq!(made.kind, Some(ModelKind::Asset));
    let finding = wrong(&made);
    let what = "the model is said to be an asset, and places 3 models, wheel first: an asset draws, \
                and places no other model";
    assert_eq!(finding.what, what);
    assert_eq!(finding.object.as_deref(), Some("trolley/wheels/wheel_1"));

    // A model that stays in the script and is made there is placed too.
    let made = trolley(
        "'asset'",
        "ka.part('deck', { ka.box(1, 0.05, 0.6) }), handle:make()",
    );
    let finding = wrong(&made);
    assert!(
        finding.what.contains("places 1 model, trolley:3:"),
        "{}",
        finding.what
    );

    // One that draws, with what a helper gives, is right.
    let made = trolley(
        "'asset'",
        "ka.part('deck', { ka.box(1, 0.05, 0.6) }), leg()",
    );
    assert_eq!(made.reading.findings, []);
    let wheel = Project::new(&[("wheel.kasset", WHEEL)]).model("wheel.kasset");
    assert_eq!(wheel.unwrap().reading.findings, []);
}

#[test]
fn a_script_that_says_nothing_is_not_judged() {
    // A table with its chairs.
    let made = trolley(
        "nil",
        "ka.part('deck', { ka.box(1, 0.05, 0.6) }), one:named('wheel_1')",
    );
    assert_eq!(made.kind, None);
    assert_eq!(made.reading.findings, []);
}

#[test]
fn points_and_volumes_are_not_drawn() {
    let things = "ka.point('light'), ka.volume('room', 1, 2, 3), \
                  ka.part('marks', { ka.point('door'), ka.volume('reach', 1, 1, 1):move(0, 1, 0) }), \
                  one:named('wheel_1')";
    let made = trolley("'assembly'", things);
    assert_eq!(made.reading.findings, []);
    // An assembly that places nothing has no error for that.
    let made = trolley("'assembly'", "ka.point('light')");
    assert_eq!(made.reading.findings, []);
}

#[test]
fn another_word_is_refused_with_the_two_that_are_right() {
    let project = Project::new(&[(
        "crate.kasset",
        "return ka.model({ version = 1, kind = 'prop', make = function()\n\
         return ka.part('crate', { ka.box(1, 1, 1) }) end })\n",
    )]);
    let error = project.model("crate.kasset").unwrap_err();
    assert_eq!(error.kind, ScriptErrorKind::Failed);
    let said = "\"kind\" of ka.model is \"prop\": there are \"asset\", \"assembly\"";
    assert!(error.what.contains(said), "{error:?}");

    // `ka api` says the same two words.
    let kind = FUNCTIONS[0].options.iter().find(|it| it.name == "kind");
    let words = kind.map(|it| it.kind.words());
    let all = ModelKind::ALL.map(ModelKind::word);
    assert_eq!(words, Some(&all[..]));
    assert!(matches!(kind.map(|it| &it.kind), Some(Kind::Word(_))));
}

/// A chair whose `ka.model` is on its second line and says `more`.
fn chair(more: &str) -> Project {
    let chair = format!(
        "-- A chair.\nreturn ka.model({{ version = 1, {more} make = function() return ka.point('chair') end }})\n"
    );
    Project::new(&[("chair.kasset", &chair)])
}

#[test]
fn a_script_says_that_its_model_is_of_use_alone() {
    for (more, standalone) in [
        ("standalone = true,", true),
        ("standalone = false,", false),
        ("", false),
    ] {
        let made = chair(more).model("chair.kasset");
        let made = made.unwrap_or_else(|error| panic!("{more}: {error}"));
        assert_eq!(made.standalone, standalone, "{more}");
        assert_eq!(made.reading.findings, [], "{more}");
    }

    // It is of the model that says it, not of the one that places it.
    let project = chair("standalone = true,");
    let room = "local chair = require('./chair.kasset')\n\
                return ka.model({ version = 1, make = function()\n\
                return ka.part('room', { chair:make() }) end })\n";
    project.write("room.kasset", room.as_bytes());
    assert!(!project.model("room.kasset").unwrap().standalone);
}

#[test]
fn standalone_that_is_neither_true_nor_false_is_refused_with_its_line() {
    for (value, is) in [("1", "a number"), ("'true'", "a text"), ("{}", "a list")] {
        let project = chair(&format!("standalone = {value},"));
        let error = project.model("chair.kasset").unwrap_err();
        let said = format!("\"standalone\" of ka.model is {is}: true or false is asked for");
        assert_error(&error, ScriptErrorKind::Failed, Some(2), &said);
    }
}
