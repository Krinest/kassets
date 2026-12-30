//! The settings that are tried, written in the text of the script: what is replaced, what is left,
//! and that nothing else changes.

mod common;

use std::fs;
use std::path::Path;
use std::sync::Arc;

use common::Project;
use kassets_core::changes::{Choices, Trial};
use kassets_core::typed::Typed;
use kassets_script::{Asked, Given, Inscribed, Stop, choose, inscribe};

const MAIN: &str = "bench.kasset";

/// A bench whose settings are those written there, over what is written before it.
fn bench(before: &str, settings: &str) -> String {
    let long = match settings.contains("\"width\"") {
        true => "s.width",
        false => "1",
    };
    format!(
        "{before}\nreturn ka.model({{\n\tversion = 1,\n\tsettings = {{\n{settings}\n\t}},\n\
         \tmake = function(s)\n\t\tlocal long = {long}\n\
         \t\treturn ka.part(\"bench\", {{ ka.box(long, 0.1, 0.4) }})\n\tend,\n}})\n"
    )
}

/// The settings of the bench, with what is tried of them.
fn tried(project: &Project, all: &[(&str, Given)]) -> Choices {
    let made = project.model(MAIN).unwrap_or_else(|why| panic!("{why}"));
    let mut trial = Trial::default();
    for (name, value) in all {
        assert!(choose(&mut trial, &made.settings, name, value.clone()));
    }
    trial.changes().choices().clone()
}

fn written(project: &Project, text: &str, tried: &Choices) -> Inscribed {
    let script = project.script(MAIN).unwrap();
    let text = Arc::from(text);
    let done = inscribe(&script, &text, tried, &project.limits, &Stop::default());
    done.unwrap_or_else(|why| panic!("{why}"))
}

/// Writes them in the text, and gives it with the names of those that are left.
fn inscribed(text: &str, all: &[(&str, Given)]) -> (String, Vec<String>) {
    let project = Project::new(&[(MAIN, text)]);
    let done = written(&project, text, &tried(&project, all));
    assert_eq!(done.written.len() + done.left.len(), all.len());
    (done.text.to_string(), done.left)
}

fn number(value: f64) -> Given {
    Given::Number(value)
}

fn word(value: &str) -> Given {
    Given::Word(value.to_owned())
}

#[test]
fn every_kind_of_value_is_written() {
    let settings = "\t\tka.length(\"width\", 1.20, { min = 0.6, max = 2 }), -- the width, 1.20\n\
        \t\tka.whole('boards', 4, { min = 2, max = 8 }),\n\
        \t\tka.angle(\"lean\", -5, { min = -20, max = 20 }),\n\
        \t\tka.number(\"share\", .5, { min = 0, max = 1 }),\n\
        \t\tka.switch(\"arms\", true),\n\
        \t\tka.choice(\"base\", 'legs', { 'legs', 'block' }),";
    let text = bench("-- ka.length(\"width\", 1.20, {})", settings);
    let all = [
        ("width", number(1.5)),
        ("boards", number(6.0)),
        ("lean", number(7.5)),
        ("share", number(0.25)),
        ("arms", Given::Switch(false)),
        ("base", word("block")),
    ];
    let (now, left) = inscribed(&text, &all);
    assert!(left.is_empty(), "{left:?}");
    let wanted = text
        .replace("1.20, { min", "1.50, { min")
        .replace("4, {", "6, {")
        .replace("-5, {", "7.5, {")
        .replace(".5, { min = 0,", "0.25, { min = 0,")
        .replace("true", "false")
        .replace("'legs', {", "'block', {");
    assert_eq!(now, wanted);
}

#[test]
fn a_computed_value_is_left_and_the_others_are_written() {
    let settings = "ka.length(\"width\", 1, { min = 0.5, max = 2 }),\n\
        ka.length(\"depth\", DEEP, { min = 0.1, max = 2 }),\n\
        ka.length(\"height\", 0.2 * 2, { min = 0.1, max = 2 }),";
    let text = bench("local DEEP = 0.4", settings);
    let all = [
        ("width", number(1.25)),
        ("depth", number(0.5)),
        ("height", number(0.6)),
    ];
    let (now, left) = inscribed(&text, &all);
    assert_eq!(left, ["depth", "height"]);
    assert_eq!(now, text.replace("\"width\", 1,", "\"width\", 1.25,"));

    // Nothing at all.
    let (now, left) = inscribed(&text, &all[1..]);
    assert_eq!((now, left.len()), (text, 2));
}

#[test]
fn the_right_one_of_two_models_is_changed() {
    // Both have a width: the first is of a peg that the bench holds.
    let peg = "local peg = ka.model({ version = 1,\n\
        settings = { ka.length(\"width\", 0.1, { min = 0.1, max = 2 }) },\n\
        make = function(s) return ka.part(\"peg\", { ka.box(s.width, 0.1, 0.1) }) end })";
    let model = "return ka.model({ version = 1,\n\
        settings = { ka.length(\"width\", 0.1, { min = 0.1, max = 2 }) },\n\
        make = function(s)\n\
        return ka.part(\"bench\", { ka.box(s.width, 0.1, 0.4), peg:make({}) }) end })";
    let text = format!("{peg}\n{model}");
    let (now, left) = inscribed(&text, &[("width", number(1.5))]);
    assert!(left.is_empty());
    let changed = model.replace("\"width\", 0.1", "\"width\", 1.5");
    assert_eq!(now, format!("{peg}\n{changed}"));
}

#[test]
fn a_setting_that_two_models_share_is_left() {
    // To write it would make the peg wider too, which nobody tried.
    let text = "local width = ka.length(\"width\", 0.2, { min = 0.1, max = 2 })\n\
        local peg = ka.model({ version = 1, settings = { width },\n\
        make = function(s) return ka.part(\"peg\", { ka.box(s.width, 0.1, 0.1) }) end })\n\
        return ka.model({ version = 1, settings = { width }, make = function(s)\n\
        return ka.part(\"bench\", { ka.box(s.width, 0.1, 0.4), peg:make({}) }) end })";
    let (now, left) = inscribed(text, &[("width", number(1.5))]);
    assert_eq!((now.as_str(), left), (text, vec!["width".to_owned()]));
}

#[test]
fn a_value_that_says_something_else_too_is_left() {
    // The limits come from the same words.
    let before = "local real = ka\n\
        local ka = { model = real.model, part = real.part, box = real.box }\n\
        function ka.length(name, value)\n\
        return real.length(name, value, { min = value - 1, max = value + 1 })\nend";
    let text = bench(before, "ka.length(\"width\", 1.5),");
    let (now, left) = inscribed(&text, &[("width", number(2.0))]);
    assert_eq!((now, left), (text, vec!["width".to_owned()]));
}

#[test]
fn settings_of_another_script_are_left() {
    let text = bench("local sizes = require('./sizes')", "sizes[1], sizes[2],");
    let sizes =
        "return { ka.length(\"width\", 1, { min = 0.5, max = 2 }), ka.switch(\"arms\", true) }";
    let project = Project::new(&[(MAIN, &text), ("sizes.luau", sizes)]);
    let tried = tried(&project, &[("width", number(1.5))]);
    let done = written(&project, &text, &tried);
    assert_eq!((&*done.text, done.left), (&*text, vec!["width".to_owned()]));
    assert!(done.written.is_empty());
}

#[test]
fn what_the_script_does_not_take_is_in_no_list() {
    let settings = "ka.length(\"width\", 1, { min = 0.5, max = 2 }), ka.switch(\"arms\", true),";
    let text = bench("", settings);
    let project = Project::new(&[(MAIN, &text)]);
    let mut kept = tried(&project, &[("arms", Given::Switch(false))]);
    kept.put("width", Some(number(9.0)), &[]);
    kept.put("gone", Some(number(9.0)), &[]);
    let done = written(&project, &text, &kept);
    assert_eq!((done.written.len(), done.left.len()), (1, 0));
    assert_eq!(&*done.text, text.replace("true", "false"));
}

#[test]
fn the_text_that_is_typed_is_the_one_that_changes() {
    let settings = "ka.length(\"width\", WIDE, { min = 0.5, max = 2 }),";
    let disk = bench("local WIDE = 1", settings);
    let text = disk.replace("WIDE, {", "1.0, {");
    let project = Project::new(&[(MAIN, &disk)]);
    let tried = tried(&project, &[("width", number(1.5))]);
    let done = written(&project, &text, &tried);
    assert_eq!(&*done.text, text.replace("1.0, {", "1.5, {"));

    // It gives by itself what was tried.
    let script = project.script(MAIN).unwrap();
    let typed = Typed::default().with(script.path(), done.text);
    let made = kassets_script::model(
        &script.with(typed),
        &Asked::default(),
        &project.limits,
        &Stop::default(),
        &mut kassets_script::Files::default(),
    );
    assert_eq!(made.unwrap().settings[0].setting.written, number(1.5));
}

#[test]
fn a_text_that_does_not_run_is_an_error() {
    let text = bench("", "ka.switch(\"arms\", true),");
    let project = Project::new(&[(MAIN, &text)]);
    let tried = tried(&project, &[("arms", Given::Switch(false))]);
    let script = project.script(MAIN).unwrap();
    let broken: Arc<str> = Arc::from(text.replace("return", "retrun"));
    let done = inscribe(&script, &broken, &tried, &project.limits, &Stop::default());
    assert!(done.is_err());
}

#[test]
fn the_demo_chair_says_what_was_tried() {
    let demo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/demo");
    let read = |name: &str| fs::read_to_string(demo.join(name)).unwrap();
    let (chair, caster) = (read("chair.kasset"), read("caster.kasset"));
    let project = Project::new(&[(MAIN, &chair), ("caster.kasset", &caster)]);
    project.copy_folder(&demo.join("textures"), "textures");
    let all = [
        ("width", number(0.62)),
        ("lean", number(12.0)),
        ("arms", Given::Switch(false)),
        ("base", word("legs")),
    ];
    let done = written(&project, &chair, &tried(&project, &all));
    assert!(done.left.is_empty(), "{:?}", done.left);
    let wanted = chair
        .replace("\"width\", 0.50,", "\"width\", 0.62,")
        .replace("\"lean\", 9,", "\"lean\", 12,")
        .replace("\"arms\", true,", "\"arms\", false,")
        .replace("\"base\", \"star\",", "\"base\", \"legs\",");
    assert_ne!(wanted, chair);
    assert_eq!(&*done.text, wanted);
}
