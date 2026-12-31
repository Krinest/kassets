//! What a point says that it holds, and where that is from each side.

mod common;

use kassets_core::glam::{Mat4, Quat, Vec3};
use kassets_core::made_of::{End, Ends, Fixing};
use kassets_script::{Made, ScriptErrorKind};

use common::{Project, assert_error, made};

/// A gate that holds these beside its post and its leaf.
fn gate(points: &str) -> String {
    format!(
        "local post = ka.part('post', {{ ka.box(0.12, 1.4, 0.12) }}):move(0, 0.7, 0)
local leaf = ka.part('leaf', {{ ka.box(1, 1, 0.04):move(0.5, 0, 0) }}):move(0.065, 0.7, 0)
return ka.part('gate', {{ post, leaf,
{points} }})"
    )
}

#[track_caller]
fn gate_with(points: &str) -> Made {
    made(&gate(points)).unwrap_or_else(|error| panic!("{error}"))
}

/// The paths of the point and of the parts that it holds.
fn paths(made: &Made, fixing: &Fixing) -> (String, Vec<String>) {
    let model = &made.reading.model;
    let ends = fixing.ends.all().iter();
    let ends = ends.map(|end| model.part_path(end.part)).collect();
    (model.part_path(fixing.point), ends)
}

fn all_paths(made: &Made) -> Vec<(String, Vec<String>)> {
    let all = made.made_of.fixings.iter();
    all.map(|fixing| paths(made, fixing)).collect()
}

fn holding(point: &str, ends: &[&str]) -> (String, Vec<String>) {
    let ends = ends.iter().map(|&end| end.to_owned()).collect();
    (point.to_owned(), ends)
}

/// Where an end is once the part puts it in the model, with its turn.
fn in_model(made: &Made, end: &End) -> Mat4 {
    let place = Vec3::from_array(end.place.at().map(|it| it as f32));
    made.reading.model.parts[end.part].world
        * Mat4::from_rotation_translation(end.place.turn(), place)
}

/// Each end of each fixing, put back by its node, is the point.
#[track_caller]
fn is_right_from_both_sides(made: &Made, count: usize) {
    let all = &made.made_of.fixings;
    assert_eq!(all.len(), count);
    for fixing in all {
        let point = made.reading.model.parts[fixing.point].world;
        for end in fixing.ends.all() {
            let (path, _) = paths(made, fixing);
            let found = in_model(made, end);
            let (at, wanted) = (found.w_axis, point.w_axis);
            assert!(at.abs_diff_eq(wanted, 1e-5), "{path}: {at}, not {wanted}");
            if end.size.is_none() {
                assert!(
                    found.abs_diff_eq(point, 1e-5),
                    "{path}: {found}, not {point}"
                );
            }
            let turn: Quat = end.place.turn();
            assert!((turn.length() - 1.0).abs() < 1e-6, "{path}: {turn}");
        }
    }
}

#[test]
fn two_parts_are_held_by_several_fixings_each_with_its_name() {
    let made = gate_with(
        "ka.point('hinge', { role = 'hinge' }):holds('post', 'leaf'):move(0.0625, 1.1, 0):named('hinge_top'),
ka.point('lock'):holds('leaf', 'post'):move(0.0625, 0.7, 0),
ka.point('foot'):anchors('post')",
    );
    let wanted = [
        holding("gate/hinge_top", &["gate/post", "gate/leaf"]),
        holding("gate/lock", &["gate/leaf", "gate/post"]),
        holding("gate/foot", &["gate/post"]),
    ];
    assert_eq!(all_paths(&made), wanted);
    let [top, _, foot] = &made.made_of.fixings[..] else {
        panic!("{:?}", made.made_of.fixings)
    };
    assert_eq!((top.what(), foot.what()), ("fixing", "anchor"));
    assert!(matches!(foot.ends, Ends::Anchored(_)));
    let near = |end: &End, wanted: [f64; 3]| {
        let far = end.place.at().into_iter().zip(wanted);
        far.map(|(one, other)| (one - other).abs())
            .fold(0.0, f64::max)
            < 1e-12
    };
    let [post, leaf] = top.ends.all() else {
        panic!("{top:?}")
    };
    assert!(near(post, [0.0625, 0.4, 0.0]) && near(leaf, [-0.0025, 0.4, 0.0]));
    // The points are points, with their words.
    let role = made.made_of.roles[top.point].as_deref();
    assert_eq!(role, Some("hinge"));
    // What was said last is what it holds, and what is read is a place.
    let made = gate_with(
        "ka.point('a'):anchors('leaf'):holds('post', 'leaf'),
ka.point('b'):holds('post', 'leaf'):anchors('leaf'),
ka.part('c', { ka.box(1, 1, 1), ka.point('in'):anchors() }):point('in'):named('d')",
    );
    let wanted = [
        holding("gate/a", &["gate/post", "gate/leaf"]),
        holding("gate/b", &["gate/leaf"]),
    ];
    assert_eq!(all_paths(&made), wanted);
}

#[test]
fn a_fixing_is_apart_from_the_hierarchy() {
    // Two boards in two crates, held by a point of a third one. The lid is in a crate, and nothing holds it.
    let made = made(
        "local board = ka.part('board', { ka.box(1, 0.1, 1) })
return ka.part('yard', {
	ka.part('left', { ka.part('crate', { board, ka.part('lid', { ka.box(1, 0.1, 1) }):move(0, 1, 0) }) }),
	ka.part('right', { board:move(1, 0, 0) }),
	ka.part('nails', { ka.point('here') }),
	ka.point('nail'):holds('left/crate/board', 'right/board'):move(0.5, 0, 0),
	ka.part('shelf', { ka.box(1, 1, 1), board:named('plank'), ka.point('screw'):holds('plank') }),
})",
    );
    let made = made.unwrap_or_else(|error| panic!("{error}"));
    let wanted = [
        holding("yard/nail", &["yard/left/crate/board", "yard/right/board"]),
        // With one name, the part that the point is in is the second.
        holding("yard/shelf/screw", &["yard/shelf/plank", "yard/shelf"]),
    ];
    assert_eq!(all_paths(&made), wanted);
    is_right_from_both_sides(&made, 2);
}

#[test]
fn the_place_of_a_fixing_is_right_from_both_sides() {
    let points = "ka.point('hinge'):turn('x', 30):turn('z', 70):holds('post', 'leaf'):move(0.0625, 1.1, 0.01),
ka.point('foot'):turn('y', 45):anchors('post')";
    is_right_from_both_sides(&gate_with(points), 2);
    // Turned one from the other, and all of it in a mirror, then in two.
    let within = |around: &str| {
        let script = format!(
            "local leaf = ka.part('leaf', {{ ka.box(1, 1, 0.04) }}):turn('y', 35):move(0.5, 0.2, 0.1)
local hinge = ka.point('hinge'):turn('x', 30):turn('y', 20):holds('post', 'leaf'):move(0.06, 0.3, 0.05)
local post = ka.part('post', {{ ka.box(0.12, 1, 0.12) }}):turn('z', 10):mirror('z')
local gate = ka.part('gate', {{ leaf, hinge, post }})
return ka.part('yard', {{ {around} }})"
        );
        made(&script).unwrap_or_else(|error| panic!("{error}"))
    };
    is_right_from_both_sides(&within("gate"), 1);
    is_right_from_both_sides(&within("gate:mirror('x'):turn('y', 15):move(3, 0, 1)"), 1);
    is_right_from_both_sides(
        &within("ka.part('pair', { gate:mirror('y') }):mirror('x')"),
        1,
    );
}

/// The lengths of a file that has a size are those of its node.
#[test]
fn a_part_with_a_size_has_the_place_before_it() {
    let stool: &[u8] =
        include_bytes!("../../kassets-core/tests/projects/0.5.0/project/furniture/stool-low.glb");
    let project = Project::new(&[
        ("kassets.toml", "[scale]\n\"stool.glb\" = 2\n"),
        (
            "main.kasset",
            "local stool = ka.file('./stool.glb')
return ka.model({ version = 1, make = function()
	local one = stool:make():named('stool')
	return ka.part('yard', { one, ka.part('floor', { ka.box(9, 0.1, 9) }) })
end })",
        ),
    ]);
    project.write("stool.glb", stool);
    let made = project.model("main.kasset").unwrap();
    let model = &made.reading.model;
    // A part of the file that draws, by its path from the yard.
    let mut drawn = (0..model.parts.len()).map(|part| (part, model.part_path(part)));
    let drawn = drawn
        .find(|(part, path)| path.starts_with("yard/stool") && model.parts[*part].mesh.is_some());
    let (_, path) = drawn.unwrap();
    let path = path.strip_prefix("yard/").unwrap();
    let script = format!(
        "local stool = ka.file('./stool.glb')
return ka.model({{ version = 1, make = function()
	local one = stool:make():named('stool')
	return ka.part('yard', {{ one, ka.part('floor', {{ ka.box(9, 0.1, 9) }}),
		ka.point('screw'):turn('y', 30):move(0.1, 0.3, 0.05):holds('{path}', 'floor') }})
end }})"
    );
    project.write("main.kasset", script.as_bytes());
    let made = project.model("main.kasset").unwrap();
    is_right_from_both_sides(&made, 1);
    let ends = made.made_of.fixings[0].ends.all();
    assert!(ends[0].size.is_some() && ends[1].size.is_none(), "{ends:?}");
}

/// A placed model that draws only in its parts: they are named, by their paths.
#[test]
fn a_part_that_draws_nothing_in_a_fixing_names_what_it_holds() {
    let refused = |wheels: &[&str]| {
        let wheels = wheels
            .iter()
            .map(|name| format!("ka.part('{name}', {{ ka.box(0.05, 0.05, 0.02) }})"));
        let wheels: Vec<String> = wheels.collect();
        let script = format!(
            "local caster = ka.model({{ version = 1, make = function()
	return ka.part('caster', {{ {} }})
end }})
return ka.model({{ version = 1, make = function()
	return ka.part('trolley', {{
		ka.part('deck', {{ ka.box(1, 0.04, 0.6) }}),
		caster:make():move(-0.4, -0.05, 0):named('caster_left'),
		ka.point('p'):holds('deck', 'caster_left'),
	}})
end }})",
            wheels.join(", ")
        );
        let made = Project::new(&[("main.kasset", &script)]).model("main.kasset");
        made.expect_err(&script).what
    };
    let said = "the fixing \"p\" holds \"caster_left\", which draws nothing itself: ";
    let one = refused(&["wheel"]);
    let wanted = format!("{said}name the part that it holds: \"caster_left/wheel\"");
    assert!(one.contains(&wanted), "{one}");
    let two = refused(&["wheel", "brake"]);
    let wanted =
        format!("{said}name a part that it holds: \"caster_left/wheel\" or \"caster_left/brake\"");
    assert!(two.contains(&wanted), "{two}");
    let five = refused(&["a", "b", "c", "d", "e"]);
    let wanted = format!(
        "{said}name a part that it holds: \"caster_left/a\", \"caster_left/b\", \"caster_left/c\" or 2 more"
    );
    assert!(five.contains(&wanted), "{five}");
}

/// The ten are the same to the last bit, wherever they are: else a build would refuse them.
#[test]
fn each_occurrence_has_its_own_fixings() {
    let script = "local gate = ka.model({ version = 1, make = function()
	local post = ka.part('post', { ka.box(0.12, 1.4, 0.12) }):turn('y', 7):move(0.1, 0.7, 0.3)
	local leaf = ka.part('leaf', { ka.box(1, 1, 0.04):move(0.5, 0, 0) }):turn('x', 3):move(0.165, 0.7, 0.3)
	return ka.part('gate', { post, leaf, ka.point('hinge'):holds('post', 'leaf'):move(0.1625, 1.1, 0.3) })
end })
return ka.model({ version = 1, make = function()
	local gates = {}
	for i = 1, 10 do
		table.insert(gates, gate:make():turn('y', i * 11):move(i / 3, 0, i / 7):named('gate_' .. i))
	end
	return ka.part('fence', gates)
end })";
    let made = Project::new(&[("main.kasset", script)]).model("main.kasset");
    let made = made.unwrap_or_else(|error| panic!("{error}"));
    is_right_from_both_sides(&made, 10);
    let places = made.made_of.fixings.iter();
    let places = places.map(|fixing| fixing.ends.all().iter().map(|end| end.place));
    let places: Vec<Vec<_>> = places.map(Iterator::collect).collect();
    assert!(places.iter().all(|place| *place == places[0]));
    let (first, last) = (&made.made_of.fixings[0], &made.made_of.fixings[9]);
    assert_eq!(paths(&made, first).0, "fence/gate_1/hinge");
    assert_eq!(
        paths(&made, last).1,
        ["fence/gate_10/post", "fence/gate_10/leaf"]
    );
}

#[test]
fn a_fixing_that_holds_nothing_is_said() {
    let refused = |points: &str, line: u32, what: &str| {
        let error = made(&gate(points)).expect_err(points);
        assert_error(&error, ScriptErrorKind::Failed, Some(line), what);
    };
    // The points begin at the fifth line of the script, and the part is made at the fourth.
    for (point, what) in [
        (
            ":holds('post', 'laef')",
            "the fixing \"hinge_top\" holds \"laef\", and the part \"gate\" has no part \"laef\": \"leaf\"?",
        ),
        (
            ":anchors('laef')",
            "the anchor \"hinge_top\" holds \"laef\", and the part \"gate\" has no part \"laef\": \"leaf\"?",
        ),
        (
            ":holds('leaf', 'leaf')",
            "the fixing \"hinge_top\" holds \"leaf\" and itself: a fixing is between two parts",
        ),
        (
            ":holds('leaf')",
            "the fixing \"hinge_top\" holds \"leaf\" to the part that it is in, \"gate\", which draws nothing itself: name two parts",
        ),
        (
            ":anchors()",
            "the anchor \"hinge_top\" holds the part that it is in, \"gate\", which draws nothing itself",
        ),
        (
            ":holds('leaf', 'hinge_top')",
            "the fixing \"hinge_top\" holds \"hinge_top\", which draws nothing itself: name a part that it holds",
        ),
    ] {
        refused(&format!("\nka.point('hinge_top'){point}"), 6, what);
    }
    refused(
        "ka.part('left', { ka.part('board', { ka.box(1, 1, 1) }) }),
ka.part('right', { ka.part('board', { ka.box(1, 1, 1) }) }),
ka.point('nail'):holds('leaf', 'board')",
        7,
        "the fixing \"nail\" holds \"board\", and the part \"gate\" has 2 parts \"board\": the path tells which, as \"left/board\" or \"right/board\"",
    );
    refused(
        "ka.part('left', { ka.part('board', { ka.box(1, 1, 1) }) }),
ka.point('nail'):holds('leaf', 'left')",
        6,
        "\"left\", which draws nothing itself: name the part that it holds: \"left/board\"",
    );
    refused(
        "ka.part('lid', { ka.box(1, 1, 1) }):holds('leaf')",
        5,
        ":holds is for a point, and \"lid\" is a part: put a point in it, or beside it",
    );
    refused(
        "ka.volume('reach', 1, 1, 1):anchors('leaf')",
        5,
        ":anchors is for a point, and \"reach\" is a volume",
    );
    // Two of one name, in either order. With an identity of its own, each is told from the other.
    for two in [
        "ka.point('hinge'):holds('post', 'leaf'), ka.point('hinge')",
        "ka.point('hinge'), ka.point('hinge'):holds('post', 'leaf')",
    ] {
        let error = made(&gate(two)).expect_err(two);
        let what = "in the part \"gate\", two parts are named \"hinge\", and one is a fixing: give each its own name with :named";
        assert_eq!(error.what, what);
    }
    gate_with(
        "ka.point('hinge', { id = 'top' }):holds('post', 'leaf'), ka.point('hinge', { id = 'low' }):holds('post', 'leaf')",
    );
    // One that is in no part holds nothing.
    let error = made("return ka.point('hinge'):holds('post', 'leaf')").unwrap_err();
    let what = "the fixing \"hinge\" is a whole model, and in no part: hold it in a part";
    assert_error(&error, ScriptErrorKind::Failed, Some(2), what);
}

#[test]
fn a_name_alone_is_that_of_the_part_that_draws() {
    let made = made(
        "local leaf = ka.part('leaf', { ka.box(1, 1, 1) })
return ka.part('yard', {
	ka.part('door', { leaf }),
	ka.part('hedge', { ka.part('leaf', { ka.point('light') }) }),
	ka.part('wall', { ka.box(1, 1, 1) }),
	ka.point('hinge'):holds('leaf', 'wall'),
})",
    );
    let made = made.unwrap_or_else(|error| panic!("{error}"));
    let wanted = [holding("yard/hinge", &["yard/door/leaf", "yard/wall"])];
    assert_eq!(all_paths(&made), wanted);
}
