//! What a script gives back, what it asks for, and how it is stopped.

mod common;

use std::collections::BTreeMap;
use std::thread;
use std::time::{Duration, Instant};

use common::{Project, assert_error, error_of, holds, value_of};
use kassets_script::{ScriptErrorKind, Stop, Value};

fn text(text: &str) -> Value {
    Value::Text(text.into())
}

#[test]
fn a_script_gives_back_values() {
    let script = r#"
        local legs = {}
        for at = 1, 3 do
            table.insert(legs, { height = at / 2, round = at == 1 })
        end
        return { name = "chair", legs = legs, seat = vector.create(0.5, 1, -2), none = {} }
    "#;
    let leg = |height, round| {
        Value::Table(BTreeMap::from([
            ("height".into(), Value::Number(height)),
            ("round".into(), Value::Bool(round)),
        ]))
    };
    let wanted = BTreeMap::from([
        ("name".into(), text("chair")),
        (
            "legs".into(),
            Value::List(vec![leg(0.5, true), leg(1.0, false), leg(1.5, false)]),
        ),
        ("seat".into(), Value::Vector([0.5, 1.0, -2.0])),
        ("none".into(), Value::List(vec![])),
    ]);
    assert_eq!(value_of(script), Ok(Value::Table(wanted)));
    assert_eq!(value_of("local a = 1"), Ok(Value::Nil));
    assert_eq!(value_of("return -0.0").unwrap(), Value::Number(-0.0));
}

#[test]
fn what_is_not_a_plain_value_is_not_given_back() {
    for (script, what) in [
        ("return { legs = { 1, print or error } }", "legs[2]"),
        ("return coroutine.create(function() end)", "thread"),
        ("return buffer.create(4)", "buffer"),
        ("return { [1.5] = 1 }", "neither"),
        ("return { [1] = 1, [3] = 3 }", "neither"),
        ("return { 1, name = 2 }", "neither"),
        ("return { [{}] = 1 }", "neither"),
        ("return '\\xff'", "UTF-8"),
        ("return 1, 2", "2 values"),
        ("coroutine.yield(1)", "yield"),
    ] {
        let error = error_of(script);
        assert_eq!(error.kind, ScriptErrorKind::Failed, "{script}: {error}");
        assert!(error.what.contains(what), "{script}: {error}");
    }
}

/// One that holds itself, one without end under it, and small ones that count for a lot.
#[test]
fn a_value_made_to_hurt_is_refused() {
    let itself = error_of("local t = {}; t.me = { t }; return t");
    assert_error(&itself, ScriptErrorKind::Failed, None, "holds itself");
    let deep = error_of("local t = {}; for _ = 1, 1e5 do t = { t } end; return t");
    assert_error(&deep, ScriptErrorKind::Failed, None, "inside each other");
    // Two million are counted: a slow machine has the time to.
    let script = "local t = {}; for _ = 1, 60 do t = { t, t } end; return t";
    let mut project = Project::new(&[("main.luau", script)]);
    project.limits.time = Duration::from_secs(60);
    let start = Instant::now();
    let many = project.run("main.luau").unwrap_err();
    println!("{:?} to count the values", start.elapsed());
    assert_error(&many, ScriptErrorKind::Failed, None, "more than");
    let long =
        "local s = string.rep('a', 5e7); local t = {}; for i = 1, 1e4 do t[i] = s end; return t";
    let long = error_of(long);
    assert_error(&long, ScriptErrorKind::TooMuchMemory, None, "memory");
    // The same table twice is not a circle.
    assert!(value_of("local t = { 1 }; return { t, t }").is_ok());
}

#[test]
fn an_error_names_its_line() {
    use ScriptErrorKind::{Failed, NotUnderstood};
    let unclosed = error_of("local a = 1\nlocal b = (a\nreturn b");
    assert_error(&unclosed, NotUnderstood, Some(3), "Expected ')'");
    let nothing = error_of("local a\n\nreturn a.width");
    assert_error(&nothing, Failed, Some(3), "attempt to index nil");
    let said = error_of("local function f()\n  error('too wide')\nend\nf()");
    assert_error(&said, Failed, Some(2), "too wide");
    assert_eq!(said.to_string(), "main.luau:2: too wide");
    // A text without its place, what is no text, and an error of a function of ours.
    let bare = error_of("\nerror('too wide', 0)");
    assert_error(&bare, Failed, Some(2), "too wide");
    let table = error_of("\n\nerror({ 1 })");
    assert_error(&table, Failed, Some(3), "not a text");
    let given = error_of("\nreturn string.find(nil, 'a')");
    assert_error(&given, Failed, Some(2), "find");

    let project = Project::new(&[
        ("main.luau", "local a = 1\nreturn require('parts/leg')"),
        (
            "parts/leg.luau",
            "local leg = {}\n\nleg.size.x = 1\nreturn leg",
        ),
        ("cut.luau", "\nreturn require('parts/cut')"),
        ("parts/cut.luau", "return { 1\n\n"),
        (
            "said.luau",
            "local fine, why = pcall(require, 'parts/leg')\nerror('leg: ' .. tostring(why))",
        ),
    ]);
    let error = project.run("main.luau").unwrap_err();
    assert_error(&error, Failed, Some(3), "attempt to index nil");
    assert_eq!(error.file.to_str(), Some("parts/leg.luau"));
    let error = project.run("cut.luau").unwrap_err();
    assert_error(&error, NotUnderstood, Some(3), "Expected '}'");
    assert_eq!(error.file.to_str(), Some("parts/cut.luau"));
    let error = project.run("said.luau").unwrap_err();
    assert_error(&error, Failed, Some(2), "parts/leg.luau:3:");
    assert_eq!(error.file.to_str(), Some("said.luau"));
}

#[test]
fn a_script_asks_for_another_of_the_project() {
    let project = Project::new(&[
        (
            "main.luau",
            "local leg = require('parts/leg')\nreturn { leg.size, require('./parts/leg.luau') == leg }",
        ),
        (
            "parts/leg.luau",
            "return { size = require('../sizes') * 2 }",
        ),
        ("sizes.luau", "return 4"),
        ("apart.luau", "require('sets')\nreturn width == nil"),
        ("sets.luau", "width = 1\nreturn width"),
        ("a.luau", "return require('b')"),
        ("b.luau", "\nreturn require('a')"),
        ("self.luau", "return require('self')"),
        ("missing.luau", "\n\nrequire('nowhere')"),
        ("number.luau", "require(1)"),
    ]);
    let wanted = Value::List(vec![Value::Number(8.0), Value::Bool(true)]);
    assert_eq!(project.run("main.luau"), Ok(wanted));
    // What a script writes in its globals stays in it.
    assert_eq!(project.run("apart.luau"), Ok(Value::Bool(true)));

    let circle = project.run("a.luau").unwrap_err();
    assert_error(&circle, ScriptErrorKind::Failed, Some(2), "a.luau");
    assert!(circle.what.contains("circle"), "{circle}");
    assert_eq!(circle.file.to_str(), Some("b.luau"));
    let itself = project.run("self.luau").unwrap_err();
    assert_error(&itself, ScriptErrorKind::Failed, Some(1), "circle");
    let missing = project.run("missing.luau").unwrap_err();
    assert_error(&missing, ScriptErrorKind::Unreadable, Some(3), "not found");
    let number = project.run("number.luau").unwrap_err();
    assert_error(&number, ScriptErrorKind::Failed, Some(1), "text");
}

#[test]
fn a_script_that_does_not_end_is_stopped() {
    for script in [
        "while true do end",
        "local function f() return f() + 1 end\nwhile true do pcall(f) end",
        // It catches what stops it.
        "while true do pcall(function() while true do end end) end",
        "while true do xpcall(function() while true do end end, function() while true do end end) end",
        "local function f() pcall(f) pcall(f) end\nwhile true do f() end",
        "while true do coroutine.wrap(function() pcall(function() while true do end end) end)() end",
        "local t = setmetatable({}, { __index = function(t, k) return t[k + 1] end })\nwhile true do pcall(function() return t[1] end) end",
        "error(setmetatable({}, { __tostring = function() while true do end end }))",
    ] {
        let mut project = Project::new(&[("main.luau", script)]);
        project.limits.time = Duration::from_millis(300);
        let start = Instant::now();
        let error = project.run("main.luau").unwrap_err();
        println!("{:?} for: {script}", start.elapsed());
        assert_eq!(error.kind, ScriptErrorKind::TooLong, "{script}: {error}");
        assert!(start.elapsed() < Duration::from_millis(1300), "{script}");
    }
    let endless = error_of("\nwhile true do\nend");
    assert!(endless.line.is_some_and(|line| line >= 2), "{endless:?}");
}

#[test]
fn a_script_is_stopped_from_another_thread() {
    let project = Project::new(&[
        ("main.luau", "while true do end"),
        ("quick.luau", "return 1"),
    ]);
    let stop = Stop::default();
    let start = Instant::now();
    let from_there = stop.clone();
    let other = thread::spawn(move || {
        thread::sleep(Duration::from_millis(200));
        from_there.stop();
    });
    let error = project.run_until("main.luau", &stop).unwrap_err();
    println!("stopped after {:?}, asked after 200 ms", start.elapsed());
    other.join().unwrap();
    assert_error(&error, ScriptErrorKind::Stopped, Some(1), "stopped");
    assert!(start.elapsed() < Duration::from_secs(1));
    // Asked before it starts.
    let error = project.run_until("main.luau", &stop).unwrap_err();
    assert_eq!(error.kind, ScriptErrorKind::Stopped);
}

#[test]
fn a_script_that_eats_memory_is_stopped() {
    for script in [
        "local t = {}\nwhile true do t[#t + 1] = {} end",
        "local s = 'a'\nwhile true do s = s .. s end",
        "return #string.rep('a', 1e9)",
        "return #table.create(6e7, 0)",
        "return buffer.len(buffer.create(1e9))",
        "local t = { string.rep('a', 1e6) }\nfor i = 2, 1e4 do t[i] = t[1] end\nreturn #table.concat(t)",
        "return #string.gsub(string.rep('a', 1e5), 'a', string.rep('b', 1e5))",
        "local t = {}\nfor i = 1, 1e9 do t[i] = coroutine.create(function() end) end",
    ] {
        let start = Instant::now();
        let error = error_of(script);
        println!("{:?} for: {script}", start.elapsed());
        let kind = error.kind;
        assert_eq!(kind, ScriptErrorKind::TooMuchMemory, "{script}: {error}");
    }
    // One that catches it has no more for that.
    holds(
        "local kept = {}
        for at = 1, 100 do
            local fine, text = pcall(string.rep, tostring(at % 10), 5e7)
            if fine then table.insert(kept, text) end
        end
        return #kept < 6",
    );
}

#[test]
fn the_same_script_gives_the_same_thing() {
    // Its order, its numbers, its random ones and the text of what has no text.
    let script = r#"
        local said = {}
        local words = {}
        for at = 1, 200 do words["word" .. at * 7919] = at end
        for word, at in words do table.insert(said, word) end
        for word in pairs(words) do table.insert(said, word) end
        for at = 1, 50 do table.insert(said, math.random()) end
        table.insert(said, tostring({}) .. tostring(print or error) .. `{ {} }`)
        table.insert(said, string.format("%* %.17g", coroutine.create(function() end), 0.1))
        table.insert(said, math.noise(0.3, 1.7, 2.9))
        return said
    "#;
    let first = value_of(script).unwrap();
    for _ in 0..5 {
        assert_eq!(value_of(script).unwrap(), first);
    }
    let Value::List(said) = first else { panic!() };
    assert_eq!(said[450], text("tablefunctiontable"));
    assert_eq!(said[451], text("thread 0.10000000000000001"));

    // Written here, so that it is also what it was with another version, on another machine.
    let random = "return { math.random(1000), math.random(1000), math.random(1000) }";
    let wanted = RANDOM.map(Value::Number).to_vec();
    assert_eq!(value_of(random), Ok(Value::List(wanted)));
}

const RANDOM: [f64; 3] = [963.0, 874.0, 13.0];

/// Those of the system differ from a machine to another in their last digit.
#[test]
fn the_maths_are_not_those_of_the_system() {
    type Maths = fn(f64) -> f64;
    let functions: [(&str, Maths); 15] = [
        ("math.sin(x)", libm::sin),
        ("math.cos(x)", libm::cos),
        ("math.tan(x)", libm::tan),
        ("math.asin(x / 40)", |x| libm::asin(x / 40.0)),
        ("math.acos(x / 40)", |x| libm::acos(x / 40.0)),
        ("math.atan(x)", libm::atan),
        ("math.atan2(x, 3)", |x| libm::atan2(x, 3.0)),
        ("math.sinh(x)", libm::sinh),
        ("math.cosh(x)", libm::cosh),
        ("math.tanh(x)", libm::tanh),
        ("math.exp(x)", libm::exp),
        ("math.log(x)", libm::log),
        ("math.log(x, 2)", libm::log2),
        ("math.log10(x)", libm::log10),
        ("x ^ 1.7", |x| libm::pow(x, 1.7)),
    ];
    for (written, function) in functions {
        let script = format!(
            "local all = {{}} for at = 1, 2000 do local x = at / 50 all[at] = {written} end return all"
        );
        let Ok(Value::List(all)) = value_of(&script) else {
            panic!("{written}")
        };
        for (at, value) in all.iter().enumerate() {
            let x = (at + 1) as f64 / 50.0;
            let Value::Number(number) = value else {
                panic!("{written}: {value:?}")
            };
            let wanted = function(x);
            assert!(
                number.to_bits() == wanted.to_bits() || (number.is_nan() && wanted.is_nan()),
                "{written} of {x}: {number}, not {wanted}"
            );
        }
        // Computed by the compiler.
        let folded = value_of(&format!(
            "return {}",
            written.replace('x', "13.7").replace("e13.7p", "exp")
        ));
        assert_eq!(folded, Ok(Value::Number(function(13.7))), "{written}");
    }
}
