//! The lines that led to each part of a model.

mod common;

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use common::Project;
use kassets_core::unsaved::number_of;
use kassets_script::{Calls, Made};

const STOOL: &str = "\
local leg = require('./leg')
local wood = ka.material('wood', {})
local function board(y)
	return ka.box(1, 0.1, 1):move(0, y, 0)
end
return ka.model({ version = 1, make = function()
	local things = { leg(0.5) }
	for i = 1, 3 do
		table.insert(things, ka.part('board', { board(i) }))
	end
	table.insert(things, things[1]:mirror('x'):named('other'))
	local bare = ka.box(1, 1, 1)
	table.insert(things, ka.part('two', { bare, ka.box(1, 2, 1):paint(wood) }))
	return ka.part('stool', things)
end })
";
const LEG: &str = "\
return function(high)
	return ka.part('leg', { ka.box(0.1, high, 0.1) })
end
";

fn stool() -> (Project, Made) {
    let project = Project::new(&[("a.kasset", STOOL), ("leg.luau", LEG)]);
    let made = project.model("a.kasset");
    (project, made.unwrap_or_else(|error| panic!("{error}")))
}

/// As they are read: `a 4 < a 9` was called by the line 9.
fn said<'a>(made: &Made, all: impl Iterator<Item = &'a Calls>) -> Vec<String> {
    let name = |script: u32| {
        let ran = &made.lines.scripts()[script as usize];
        ran.path.file_stem().unwrap().to_string_lossy().into_owned()
    };
    let one = |calls: &Calls| {
        let lines = calls.iter();
        let lines = lines.map(|line| format!("{} {}", name(line.script), line.line));
        lines.collect::<Vec<_>>().join(" < ")
    };
    all.map(one).collect()
}

#[test]
fn the_lines_that_led_to_a_part_are_noted() {
    let (_, made) = stool();
    let parts = &made.reading.model.parts;
    let names: Vec<&str> = parts.iter().map(|part| part.name.as_str()).collect();
    let all = ["stool", "leg", "board", "board", "board", "other", "two"];
    assert_eq!(names, all);
    let own = |part| said(&made, made.lines.of_part(part));
    let shapes = |part, material| said(&made, made.lines.of_shapes(part, material));
    assert_eq!(own(0), ["a 14"]);
    assert_eq!(own(1), ["leg 2 < a 7"]);
    assert_eq!(shapes(1, None), ["leg 2 < a 7"]);
    assert_eq!(own(2), ["a 9"]);
    assert_eq!(shapes(2, None), ["a 4 < a 9"]);
    // A copy says where it was given its name, then where what it is a copy of was made.
    assert_eq!(own(5), ["a 11", "leg 2 < a 7"]);
    assert_eq!(shapes(5, None), ["leg 2 < a 7"]);
    // Each material has the lines of its own shapes.
    assert_eq!(shapes(6, None), ["a 12"]);
    assert_eq!(shapes(6, Some(0)), ["a 13"]);

    // All that a loop makes on a line shares its lines.
    let of = |part| made.lines.of_shapes(part, None).next().unwrap();
    assert!(Arc::ptr_eq(of(2), of(4)));
}

#[test]
fn parts_that_share_a_mesh_keep_their_own_lines() {
    let twice = "\
return ka.model({ version = 1, make = function()
	local one = ka.part('box', { ka.box(1, 1, 1) })
	local other = ka.part('box', { ka.box(1, 1, 1) })
	return ka.part('boxes', { one, other:move(2, 0, 0) })
end })
";
    let made = Project::new(&[("a.kasset", twice)])
        .model("a.kasset")
        .unwrap();
    let parts = &made.reading.model.parts;
    assert_eq!(parts[1].mesh, parts[2].mesh);
    for (part, line) in [(1, "a 2"), (2, "a 3")] {
        assert_eq!(said(&made, made.lines.of_part(part)), [line]);
        assert_eq!(said(&made, made.lines.of_shapes(part, None)), [line]);
    }
}

#[test]
fn the_lines_are_those_of_the_text_that_ran() {
    let (project, made) = stool();
    let folder = project.folder();
    let path = |name: &str| folder.root().join(name);
    let is_right = |name: &str, text: &str| made.lines.is_right(&path(name), &number_of(text));
    assert!(is_right("a.kasset", STOOL) && is_right("leg.luau", LEG));
    assert!(!is_right("a.kasset", LEG) && !is_right("b.kasset", STOOL));
    assert!(
        !made
            .lines
            .is_right(Path::new("a.kasset"), &number_of(STOOL))
    );

    // As it is shown: whatever ends its lines.
    project.write("a.kasset", STOOL.replace('\n', "\r\n").as_bytes());
    let made = project.model("a.kasset").unwrap();
    assert!(made.lines.is_right(&path("a.kasset"), &number_of(STOOL)));
    assert_eq!(said(&made, made.lines.of_part(0)), ["a 14"]);
}

/// The same for the demo chair.
#[test]
fn what_the_lines_of_the_demo_chair_take() {
    let root = Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../..");
    let project = Project::new(&[]);
    for name in ["chair.kasset", "caster.kasset"] {
        let script = root.join("docs/scripts").join(name);
        project.write(name, &std::fs::read(script).unwrap());
    }
    project.copy_folder(&root.join("assets/demo/textures"), "textures");
    for turn in 0..5 {
        let made = project.model("chair.kasset").unwrap();
        println!("run {turn}: {:?}", made.took);
        // Its casters are made by the other script.
        let lead = |part| said(&made, made.lines.of_part(part)).join(", ");
        let parts = 0..made.reading.model.parts.len();
        assert!(parts.into_iter().any(|part| lead(part).contains("caster ")));
    }
}

/// Run by hand with `--show-output`: what it takes is of the machine.
#[test]
fn the_lines_of_ten_thousand_shapes_cost_little() {
    let many = "\
local function deep(level, i)
	if level > 0 then
		return deep(level - 1, i)
	end
	return ka.box(0.01, 0.01, 0.01):move(i * 0.02, 0, 0)
end
return ka.model({ version = 1, make = function()
	local things = {}
	for i = 1, 10000 do
		things[i] = ka.part('box', { deep(8, i) })
	end
	return ka.part('many', things)
end })
";
    let project = Project::new(&[("many.kasset", many)]);
    for turn in 0..5 {
        let start = Instant::now();
        let made = project.model("many.kasset").unwrap();
        println!("run {turn}: {:?}, {:?}", start.elapsed(), made.took);
        assert_eq!(made.reading.model.parts.len(), 10_001);
        assert_eq!(
            said(&made, made.lines.of_shapes(10_000, None)),
            ["many 5 < many 3 < many 10"]
        );
    }
}
