//! The movements that a script declares, and the places that are noted along them: only places change,
//! a wheel keeps its turns, and a moment between two that are noted is where the script puts it.

mod common;

use std::f32::consts::TAU;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use kassets_core::Model;
use kassets_core::glam::{Mat4, Vec3};
use kassets_core::motions::{Motion, Noted};
use kassets_core::threads::cores;
use kassets_script::api::FUNCTIONS;
use kassets_script::motions::{Runs, TOLERANCE, Unnoted, note};
use kassets_script::{Asked, Files, Given, Made, ScriptError, ScriptErrorKind, Stop, model};

use common::Project;

/// A leaf of a gate, which turns around its hinge.
const LEAF: &str = "\
return ka.model({
	version = 1,
	settings = { ka.angle('open', 0, { min = 0, max = 90 }) },
	make = function(s)
		local board = ka.part('board', { ka.box(1.2, 1, 0.04):move(0.6, 0.5, 0) })
		return ka.part('leaf', { board:turn('y', -s.open) })
	end,
})
";

/// Two leaves of one model: the left one opens in the first half of the movement, the right one, a
/// mirror, in the second.
const GATE: &str = "\
local leaf = require('./leaf.kasset')
return ka.model({
	version = 1,
	settings = { ka.number('open', 0, { min = 0, max = 1 }) },
	motions = { ka.motion('open', 'open', 0, 1, { seconds = 2 }) },
	make = function(s)
		local first = math.min(s.open * 2, 1) * 90
		local second = math.max(s.open * 2 - 1, 0) * 90
		return ka.part('gate', {
			ka.part('post', { ka.box(0.1, 1.2, 0.1) }),
			leaf:make({ open = first }):named('left'):move(-1.2, 0, 0),
			leaf:make({ open = second }):named('right'):mirror('x'):move(1.2, 0, 0),
		})
	end,
})
";

/// A wheel on a cart: 0 and 360 degrees are one place for the script.
const CART: &str = "\
return ka.model({
	version = 1,
	settings = { ka.number('turns', 0, { min = 0, max = 1000 }) },
	motions = {
		ka.motion('one', 'turns', 0, 1, { seconds = 1 }),
		ka.motion('three', 'turns', 0, 3, { seconds = 3 }),
		ka.motion('half', 'turns', 0, 0.5, { seconds = 1 }),
		ka.motion('back', 'turns', 3, 0, { seconds = 2 }),
		ka.motion('fast', 'turns', 0, 1000, { seconds = 2 }),
	},
	make = function(s)
		local wheel = ka.part('wheel', { ka.box(0.05, 0.6, 0.6) }):turn('x', (s.turns % 1) * 360)
		return ka.part('cart', { ka.part('body', { ka.box(1, 0.2, 0.5) }), wheel:move(0, 0.3, 0) })
	end,
})
";

/// A hinge, a slide, a crank that turns and slides at once, and a leaf at the end of a long arm that
/// turns its own way.
const MACHINE: &str = "\
return ka.model({
	version = 1,
	settings = { ka.angle('a', 0, { min = 0, max = 90 }) },
	motions = { ka.motion('go', 'a', 0, 90, { seconds = 2 }) },
	make = function(s)
		local door = ka.part('door', { ka.box(0.8, 2, 0.04):move(0.4, 0, 0) }):turn('y', -s.a)
		local drawer = ka.part('drawer', { ka.box(0.5, 0.2, 0.5) }):move(0, 0, s.a / 200)
		local pin = ka.part('pin', { ka.box(0.05, 0.05, 0.2) }):move(0.3, 0, 0):turn('z', s.a * 4)
		local leaf = ka.part('leaf', { ka.box(1, 0.02, 0.4):move(0.5, 0, 0) }):turn('y', s.a * 2):move(2, 0, 0)
		local arm = ka.part('arm', { ka.box(2, 0.05, 0.05):move(1, 0, 0), leaf }):turn('z', s.a)
		return ka.part('machine', { door, drawer, pin, arm:move(0, 1, 0) })
	end,
})
";

/// A frame whose `make` adds `lock` to its things, along a movement `open` from 0 to 90.
fn frame(lock: &str) -> String {
    format!(
        "\
return ka.model({{
	version = 1,
	settings = {{ ka.angle('open', 0, {{ min = 0, max = 90 }}) }},
	motions = {{ ka.motion('open', 'open', 0, 90, {{ seconds = 1 }}) }},
	make = function(s)
		local things = {{ ka.part('post', {{ ka.box(0.1, 1, 0.1) }}) }}
		{lock}
		return ka.part('frame', things)
	end,
}})
"
    )
}

/// The model as written, and one of its movements noted.
fn noted(project: &Project, name: &str, motion: &str) -> (Made, Motion, Result<Noted, Unnoted>) {
    let rest = project
        .model(name)
        .unwrap_or_else(|error| panic!("{error}"));
    let motion = motion_of(&rest, motion);
    let noted = noted_with(project, name, (&rest, &motion), &mut Runs::new(1));
    (rest, motion, noted)
}

fn motion_of(rest: &Made, name: &str) -> Motion {
    let found = rest.motions.iter().find(|it| it.name == name);
    found
        .unwrap_or_else(|| panic!("no movement {name}"))
        .clone()
}

/// A movement of `rest` noted with what `runs` ran before.
fn noted_with(
    project: &Project,
    name: &str,
    (rest, motion): (&Made, &Motion),
    runs: &mut Runs,
) -> Result<Noted, Unnoted> {
    let run = |asked: &Asked| project.model_with(name, asked).0;
    note(motion, rest, &Asked::default(), &Stop::default(), runs, run)
}

fn noted_well(project: &Project, name: &str, motion: &str) -> (Made, Motion, Noted) {
    let (rest, motion, noted) = noted(project, name, motion);
    let noted = noted.unwrap_or_else(|error| panic!("{}: {error}", motion.name));
    (rest, motion, noted)
}

fn refused(project: &Project, name: &str, motion: &str) -> String {
    match noted(project, name, motion).2 {
        Err(Unnoted::Refused(what)) => what,
        other => panic!("{motion} is not refused: {other:?}"),
    }
}

/// From the space of each part to that of the model.
fn worlds(model: &Model, locals: &[Mat4]) -> Vec<Mat4> {
    let mut worlds: Vec<Mat4> = Vec::with_capacity(locals.len());
    for (part, local) in model.parts.iter().zip(locals) {
        let above = part.parent.map_or(Mat4::IDENTITY, |parent| worlds[parent]);
        worlds.push(above * *local);
    }
    worlds
}

fn locals_of(model: &Model) -> Vec<Mat4> {
    model.parts.iter().map(|part| part.local).collect()
}

/// At times that are not those of the moments, each corner of each part is within the tolerance of
/// where the script puts it there.
fn follows(project: &Project, name: &str, rest: &Made, motion: &Motion, noted: &Noted) {
    let model = &rest.reading.model;
    const STEPS: usize = 37;
    for step in 0..=STEPS {
        let share = step as f64 / STEPS as f64;
        let seconds = (share * motion.seconds) as f32;
        let asked = Asked {
            settings: [(
                motion.setting.clone(),
                Given::Number(motion.value_at(share)),
            )]
            .into(),
            ..Asked::default()
        };
        let made = project.model_with(name, &asked).0.unwrap();
        let mut locals = locals_of(model);
        for (part, local) in noted.at(seconds) {
            locals[part] = local;
        }
        let shown = worlds(model, &locals);
        let given = worlds(&made.reading.model, &locals_of(&made.reading.model));
        for (part, it) in model.parts.iter().enumerate() {
            let Some(bounds) = it.mesh.and_then(|mesh| model.meshes[mesh].bounds()) else {
                continue;
            };
            for corner in 0..8 {
                let pick = |bit: usize, axis: usize| match (corner >> bit) & 1 {
                    0 => bounds.min[axis],
                    _ => bounds.max[axis],
                };
                let corner = Vec3::new(pick(0, 0), pick(1, 1), pick(2, 2));
                let far = shown[part]
                    .transform_point3(corner)
                    .distance(given[part].transform_point3(corner));
                let path = model.part_path(part);
                let what = format!("{} at {seconds} s: {path} is {far} m away", motion.name);
                assert!(far <= TOLERANCE + 1e-5, "{what}");
            }
        }
    }
}

/// The parts that move, by their paths.
fn moving(rest: &Made, noted: &Noted) -> Vec<String> {
    let model = &rest.reading.model;
    let tracks = noted.tracks.iter();
    tracks.map(|track| model.part_path(track.part)).collect()
}

#[test]
fn a_movement_of_a_gate_moves_two_occurrences_at_two_times() {
    let project = Project::new(&[("gate.kasset", GATE), ("leaf.kasset", LEAF)]);
    let (rest, motion, noted) = noted_well(&project, "gate.kasset", "open");
    assert_eq!(
        moving(&rest, &noted),
        ["gate/left/board", "gate/right/board"]
    );
    assert_eq!(noted.times.first(), Some(&0.0));
    assert_eq!(noted.times.last(), Some(&2.0));
    assert_eq!(noted.values.first(), Some(&0.0));
    assert_eq!(noted.values.last(), Some(&1.0));
    follows(&project, "gate.kasset", &rest, &motion, &noted);
    // The left one is open at the half, the right one starts there: each its own way.
    let model = &rest.reading.model;
    let board = |side: &str, seconds: f32| {
        let part = model.part_at(&format!("gate/{side}/board")).unwrap();
        let (_, local) = noted.at(seconds).find(|(it, _)| *it == part).unwrap();
        worlds(model, &locals_with(model, part, local))[part].transform_vector3(Vec3::X)
    };
    let still = |side: &str, seconds: f32| board(side, seconds).abs_diff_eq(board(side, 0.0), 1e-5);
    assert!(still("right", 0.5) && still("right", 1.0) && !still("left", 0.5));
    assert!(!still("right", 1.5) && board("left", 1.5).abs_diff_eq(board("left", 2.0), 1e-5));
    // Open, each has turned by a quarter of a turn.
    for side in ["left", "right"] {
        let turned = board(side, 2.0).dot(board(side, 0.0));
        assert!(turned.abs() < 1e-4, "{side}: {turned}");
    }
}

#[test]
fn a_latch_may_come_and_go_along_a_movement() {
    let gate = |latch: &str| {
        let leaf = "ka.part('leaf', { ka.box(1, 1, 0.04):move(0.5, 0, 0) }):turn('y', s.open)";
        frame(&format!(
            "{latch}
		table.insert(things, {leaf}:move(0.055, 0, 0))"
        ))
    };
    let closed = "if s.open == 0 then table.insert(things, HOLDS) end";
    let holds = "ka.point('latch', { role = 'latch' }):move(0.05, 0.2, 0):holds('post', 'leaf')";
    let anchors = "ka.point('latch'):move(0, -0.5, 0):anchors('post')";
    for latch in [
        closed.replace("HOLDS", holds),
        closed.replace("HOLDS", anchors),
        // It comes on the way, and it moved before it goes.
        closed
            .replace("HOLDS", holds)
            .replace("s.open == 0", "s.open > 80"),
        closed
            .replace("HOLDS", &format!("{holds}:move(0, s.open / 1000, 0)"))
            .replace("s.open == 0", "s.open < 50"),
    ] {
        let project = Project::new(&[("gate.kasset", &gate(&latch))]);
        let (rest, motion, noted) = noted_well(&project, "gate.kasset", "open");
        assert_eq!(moving(&rest, &noted), ["frame/leaf"], "{latch}");
        if latch.contains("s.open == 0") {
            // At rest, the leaf comes after a latch that the runs have not.
            let leaf = rest.reading.model.part_at("frame/leaf").unwrap();
            let end = noted.at(motion.seconds as f32).find(|(it, _)| *it == leaf);
            let (_, end) = end.unwrap();
            assert!(end.transform_vector3(Vec3::X).dot(Vec3::X).abs() < 1e-4);
        }
    }

    // What holds nothing, and what draws, are to be there all along.
    for (thing, name) in [
        ("ka.point('spot', { role = 'lamp' })", "spot"),
        ("ka.volume('room', 1, 1, 1)", "room"),
        ("ka.part('bolt', { ka.box(0.1, 0.1, 0.1) })", "bolt"),
    ] {
        let project = Project::new(&[("gate.kasset", &gate(&closed.replace("HOLDS", thing)))]);
        let said = refused(&project, "gate.kasset", "open");
        let expected = format!("the movement open makes frame/{name} go at open = 22.5");
        assert_eq!(said, expected);
    }
}

/// A crate of one part, and a variant that tints it.
const CRATE: &str = "return ka.model({ version = 1, make = function()
	return ka.part('crate', { ka.box(1, 1, 1):move(0, 0.5, 0):paint(ka.material('wood', { tint = '#8a5a3c' })) })
end })";
const RED: &str = "version = 1\nname = \"Red\"\nmodel = \"crate.kasset\"\n\n[[change]]\non = { object = \"crate\" }\ntint = \"#aa0000\"\n";

/// A gate whose latch is there while it is closed, then `crates`, and what a hand did to them.
fn latched(crates: &str, tables: &str) -> Project {
    let latch = "ka.point('latch', { role = 'latch' }):move(0.05, 0.2, 0):holds('post', 'leaf')";
    let leaf = "ka.part('leaf', { ka.box(1, 1, 0.04):move(0.5, 0, 0) }):turn('y', s.open)";
    let gate = frame(&format!(
        "if s.open == 0 then table.insert(things, {latch}) end
		table.insert(things, {leaf}:move(0.055, 0, 0))
		{crates}"
    ))
    .replace(
        "version = 1,",
        "version = 1,\n\tplaced = './gate.placed.toml',",
    );
    let gate = format!("local crate = require('./crate.kasset')\n{gate}");
    let project = Project::new(&[
        ("gate.kasset", &gate),
        ("crate.kasset", CRATE),
        ("gate.placed.toml", &format!("version = 1\n\n{tables}")),
    ]);
    project.write("kassets/variants/red-2k4p.toml", RED.as_bytes());
    project
}

#[test]
fn a_piece_put_by_hand_after_a_latch_is_said_only_when_the_movement_moves_it() {
    let put = "[[placed]]\nkey = \"frame/crate_1\"\nat = [2, 0, 1]\n";
    let crate_at =
        |at: &str| format!("table.insert(things, crate:make():move({at}):named('crate_1'))");
    // Once the latch has gone, crate_2 has the rank that crate_1 had at rest.
    let two = format!(
        "{}\n\t\ttable.insert(things, crate:make():move(3, 0, 0):named('crate_2'))",
        crate_at("2, 0, 0")
    );
    let (_, _, noted) = noted_well(&latched(&two, put), "gate.kasset", "open");
    assert!(noted.stays.is_empty(), "{:?}", noted.stays);
    // The last one has no rank in a run without the latch, and the script moves it.
    let project = latched(&crate_at("2 + s.open / 100, 0, 0"), put);
    let (rest, _, noted) = noted_well(&project, "gate.kasset", "open");
    let moved = rest.reading.model.part_at("frame/crate_1").unwrap();
    assert_eq!(noted.stays, [moved]);
}

#[test]
fn a_variant_placed_after_a_latch_lets_the_movement_be_noted() {
    let crates = "table.insert(things, crate:make({}, { variant = 'red-2k4p' }):move(2, 0, 0):named('crate_1'))";
    let (rest, _, noted) = noted_well(&latched(crates, ""), "gate.kasset", "open");
    assert_eq!(rest.reading.model.dressed.len(), 1);
    assert_eq!(moving(&rest, &noted), ["frame/leaf"]);
}

fn locals_with(model: &Model, part: usize, local: Mat4) -> Vec<Mat4> {
    let mut locals = locals_of(model);
    locals[part] = local;
    locals
}

#[test]
fn a_movement_that_changes_a_shape_is_refused() {
    for (lock, said) in [
        (
            "table.insert(things, ka.part('lock', { ka.box(0.1 + s.open / 1000, 0.1, 0.1) }))",
            "the movement open changes the shape of frame/lock at open = 22.5",
        ),
        (
            "table.insert(things, ka.part('lock', { ka.box(0.1, 0.1, 0.1):paint(ka.material('lamp', { tint = if s.open > 45 then '#ff0000' else '#000000' })) }))",
            "the movement open changes the material of frame/lock at open = 67.5",
        ),
        (
            "if s.open > 45 then table.insert(things, ka.point('bolt')) end",
            "the movement open makes frame/bolt come at open = 67.5",
        ),
        (
            "if s.open < 45 then table.insert(things, ka.point('bolt')) end",
            "the movement open makes frame/bolt go at open = 45",
        ),
        (
            "table.insert(things, ka.part(if s.open > 45 then 'lock_open' else 'lock', { ka.box(0.1, 0.1, 0.1) }))",
            "the movement open renames frame/lock as lock_open at open = 67.5",
        ),
    ] {
        let project = Project::new(&[("frame.kasset", &frame(lock))]);
        assert_eq!(refused(&project, "frame.kasset", "open"), said);
    }
    // What only moves is noted.
    let lock =
        "table.insert(things, ka.part('lock', { ka.box(0.1, 0.1, 0.1) }):move(0, s.open / 900, 0))";
    let project = Project::new(&[("frame.kasset", &frame(lock))]);
    let (rest, _, noted) = noted_well(&project, "frame.kasset", "open");
    assert_eq!(moving(&rest, &noted), ["frame/lock"]);
}

/// How many turns a part makes around X, read at many times between the moments.
fn turns_of(rest: &Made, noted: &Noted, path: &str) -> f32 {
    let part = rest.reading.model.part_at(path).unwrap();
    let angle = |seconds: f32| {
        let (_, local) = noted.at(seconds).find(|(it, _)| *it == part).unwrap();
        let up = local.transform_vector3(Vec3::Y);
        up.z.atan2(up.y)
    };
    const STEPS: usize = 2000;
    let mut last = angle(0.0);
    let mut total = 0.0;
    for step in 1..=STEPS {
        let now = angle(noted.seconds() * step as f32 / STEPS as f32);
        let mut turned = now - last;
        if turned > TAU / 2.0 {
            turned -= TAU;
        } else if turned < -TAU / 2.0 {
            turned += TAU;
        }
        total += turned;
        last = now;
    }
    total / TAU
}

#[test]
fn a_wheel_keeps_its_turns() {
    let project = Project::new(&[("cart.kasset", CART)]);
    for (motion, turns) in [("one", 1.0), ("three", 3.0), ("half", 0.5), ("back", -3.0)] {
        let (rest, motion, noted) = noted_well(&project, "cart.kasset", motion);
        assert_eq!(moving(&rest, &noted), ["cart/wheel"], "{}", motion.name);
        let made = turns_of(&rest, &noted, "cart/wheel");
        assert!((made - turns).abs() < 0.01, "{}: {made} turns", motion.name);
        // Two that follow are on the same side.
        let rotations = &noted.tracks[0].rotations;
        assert!(rotations.windows(2).all(|two| two[0].dot(two[1]) > 0.0));
        follows(&project, "cart.kasset", &rest, &motion, &noted);
    }
}

#[test]
fn a_wheel_too_fast_is_refused() {
    let project = Project::new(&[("cart.kasset", CART)]);
    let said = refused(&project, "cart.kasset", "fast");
    let wanted = "the movement fast moves cart/wheel too fast to be noted: more than 1,000 moments at turns = ";
    assert!(said.starts_with(wanted), "{said}");
}

#[test]
fn a_place_between_two_moments_is_where_the_script_puts_it() {
    let project = Project::new(&[("machine.kasset", MACHINE)]);
    let (rest, motion, noted) = noted_well(&project, "machine.kasset", "go");
    let paths = [
        "machine/door",
        "machine/drawer",
        "machine/pin",
        "machine/arm",
        "machine/arm/leaf",
    ];
    assert_eq!(moving(&rest, &noted), paths);
    follows(&project, "machine.kasset", &rest, &motion, &noted);
    // A hinge and a slide need no moment between the first ones: the crank and the leaf do.
    assert!(noted.times.len() > 5, "{:?}", noted.times);
    assert!(noted.times.len() < 200, "{}", noted.times.len());
}

#[test]
fn a_model_says_its_movements_and_an_assembly_none_of_those_it_places() {
    let motion = FUNCTIONS.iter().find(|it| it.name == "motion").unwrap();
    let placing = "\
local cupboard = require('./cupboard.kasset')
return ka.model({ version = 1, make = function()
	return ka.part('room', { cupboard:make({ open = 30 }) })
end })
";
    let project = Project::new(&[
        ("cupboard.kasset", motion.example),
        ("room.kasset", placing),
    ]);
    let cupboard = project.model("cupboard.kasset").unwrap();
    let said = |name: &str, setting: &str, from: f64, to: f64, seconds: f64| Motion {
        name: name.into(),
        setting: setting.into(),
        from,
        to,
        seconds,
    };
    let wanted = [
        said("open", "open", 0.0, 110.0, 1.5),
        said("close", "open", 110.0, 0.0, 1.0),
    ];
    assert_eq!(cupboard.motions, wanted);
    assert!(project.model("room.kasset").unwrap().motions.is_empty());
    // At rest, as its settings say: the movements change nothing of it.
    let example = motion.example;
    let start = example.find("\tmotions = {").unwrap();
    let end = start + example[start..].find("\t},\n").unwrap() + "\t},\n".len();
    let without = format!("{}{}", &example[..start], &example[end..]);
    let project = Project::new(&[("cupboard.kasset", &without)]);
    let alone = project.model("cupboard.kasset");
    let alone = alone.map(|made| format!("{:?}", made.reading.model));
    assert_eq!(alone, Ok(format!("{:?}", cupboard.reading.model)));
}

#[test]
fn a_list_of_movements_says_what_is_wrong_in_it() {
    let model = |motions: &str| {
        format!(
            "return ka.model({{ version = 1, settings = {{ ka.angle('open', 0, {{ min = 0, max = 90 }}) }}, motions = {{ {motions} }}, make = function(s) return ka.point('a') end }})"
        )
    };
    for (motions, said) in [
        (
            "ka.motion('open', 'open', 0, 90, { seconds = 1 }), ka.motion('open', 'open', 90, 0, { seconds = 1 })",
            "two movements are called \"open\"",
        ),
        (
            "2",
            "thing 1 of \"motions\" of ka.model is a number: a movement is asked for, as ka.motion gives",
        ),
        (
            "ka.motion('open', 'opne', 0, 90, { seconds = 1 })",
            "the movement \"open\" goes along \"opne\", which is no setting of the model: \"open\"?",
        ),
        (
            "ka.motion('open', 'open', -10, 90, { seconds = 1 })",
            "the movement \"open\" reaches -10, and \"open\" goes from 0 to 90",
        ),
        (
            "ka.motion('open', 'open', 0, 90)",
            "ka.motion needs \"seconds\" between { }: a number",
        ),
    ] {
        let error = common::error_of(&model(motions));
        assert_eq!(error.kind, ScriptErrorKind::Failed, "{motions}");
        assert_eq!(error.what, said, "{motions}");
    }
}

#[test]
fn noting_stops_when_it_is_asked_and_says_the_value_a_script_fails_at() {
    let project = Project::new(&[("machine.kasset", MACHINE)]);
    let rest = project.model("machine.kasset").unwrap();
    let stop = Stop::default();
    stop.stop();
    let run = |asked: &Asked| project.model_with("machine.kasset", asked).0;
    let stopped = note(
        &rest.motions[0],
        &rest,
        &Asked::default(),
        &stop,
        &mut Runs::new(1),
        run,
    );
    assert_eq!(stopped, Err(Unnoted::Stopped));

    let lock = "if s.open > 45 then error('stuck') end";
    let project = Project::new(&[("frame.kasset", &frame(lock))]);
    match noted(&project, "frame.kasset", "open").2 {
        Err(Unnoted::Run { with, error }) => {
            assert_eq!(with, "open = 67.5");
            assert!(error.what.contains("stuck"), "{error}");
        }
        other => panic!("{other:?}"),
    }
}

/// Nobody typed the digits of a value on the way: it is as short as it can be told apart. An end is as
/// it was typed.
#[test]
fn a_refusal_of_a_movement_gives_a_short_value() {
    // The largest value of the setting, which is the end of its movement, and where the shape changes.
    for (end, change, said) in [
        ("100000", "s.spin > 9000 and s.spin < 10000", "9196.986"),
        ("90", "s.spin > 45", "67.5"),
        ("0.02", "s.spin > 0.0018 and s.spin < 0.0019", "0.00184"),
        ("0.123456", "s.spin > 0.12", "0.123456"),
    ] {
        let script = format!(
            "\
return ka.model({{
	version = 1,
	settings = {{ ka.number('spin', 0, {{ min = 0, max = {end} }}) }},
	motions = {{ ka.motion('spin', 'spin', 0, {end}, {{ seconds = 1 }}) }},
	make = function(s)
		return ka.part('drum', {{ ka.box(if {change} then 2 else 1, 1, 1) }})
	end,
}})
"
        );
        let project = Project::new(&[("drum.kasset", &script)]);
        let wanted = format!("the movement spin changes the shape of drum at spin = {said}");
        assert_eq!(refused(&project, "drum.kasset", "spin"), wanted);
    }
}

/// The example of a hinge, as the page has it whole.
#[test]
fn the_hinge_of_the_page_opens_in_place() {
    const HINGE: &str = include_str!("../../../docs/scripts/gate.kasset");
    let page = include_str!("../../../docs/scripts.md");
    assert!(page.contains(&format!("```lua\n{HINGE}```\n")));

    let project = Project::new(&[("gate.kasset", HINGE)]);
    for open in [0.0, 30.0, 90.0] {
        let asked = Asked {
            settings: [("open".to_owned(), Given::Number(open))].into(),
            ..Asked::default()
        };
        let made = project.model_with("gate.kasset", &asked).0;
        let model = made.unwrap_or_else(|error| panic!("{error}")).reading.model;
        let [post, door] = ["gate/post/hinge", "gate/door/hinge"]
            .map(|path| model.parts[model.part_at(path).expect(path)].world);
        assert!(post.w_axis.abs_diff_eq(door.w_axis, 1e-6), "{open}: {door}");
        // Its far side comes to the front, on a circle around the hinge.
        let far = door.transform_vector3(Vec3::X);
        let (sin, cos) = (open as f32).to_radians().sin_cos();
        assert!(
            far.abs_diff_eq(Vec3::new(cos, 0.0, sin), 1e-6),
            "{open}: {far}"
        );
    }

    let (rest, motion, noted) = noted_well(&project, "gate.kasset", "open");
    assert_eq!(moving(&rest, &noted), ["gate/door"]);
    follows(&project, "gate.kasset", &rest, &motion, &noted);
}

/// What is noted, to the last bit: the shortest text of a number that gives it back.
fn bits(noted: &Result<Noted, Unnoted>) -> String {
    format!("{noted:?}")
}

/// A wheel that turns a hundred times.
const WHEEL: &str = "\
return ka.model({
	version = 1,
	settings = { ka.number('turns', 0, { min = 0, max = 100 }) },
	motions = { ka.motion('roll', 'turns', 0, 100, { seconds = 10 }) },
	make = function(s)
		local wheel = ka.part('wheel', { ka.box(0.05, 0.6, 0.6) }):turn('x', (s.turns % 1) * 360)
		return ka.part('cart', { ka.part('body', { ka.box(1, 0.2, 0.5) }), wheel:move(0, 0.3, 0) })
	end,
})
";

#[test]
fn a_movement_is_noted_the_same_on_one_core_and_on_many() {
    let leaf = "ka.part('leaf', { ka.box(1, 1, 0.04):move(0.5, 0, 0) }):turn('y', s.open)";
    let door = frame(&format!("table.insert(things, {leaf}:move(0.055, 0, 0))"));
    let jumps = frame(
        "table.insert(things, ka.part('lid', { ka.box(1, 0.1, 1) }):move(0, if s.open > 45 then 1 else 0, 0))",
    );
    let fails = frame("if s.open > 30 then error('stuck') end");
    let latch = "ka.point('latch', { role = 'latch' }):move(0.05, 0.2, 0):holds('post', 'leaf')";
    let latched_door = frame(&format!(
        "if s.open == 0 then table.insert(things, {latch}) end
		table.insert(things, {leaf}:move(0.055, 0, 0))"
    ));
    let put = "[[placed]]\nkey = \"frame/crate_1\"\nat = [2, 0, 1]\n";
    let by_hand = latched(
        "table.insert(things, crate:make():move(2 + s.open / 100, 0, 0):named('crate_1'))",
        put,
    );
    let projects = [
        (
            Project::new(&[("gate.kasset", &door)]),
            "gate.kasset",
            "open",
        ),
        (
            Project::new(&[("cart.kasset", WHEEL)]),
            "cart.kasset",
            "roll",
        ),
        (
            Project::new(&[("gate.kasset", &jumps)]),
            "gate.kasset",
            "open",
        ),
        (
            Project::new(&[("gate.kasset", &fails)]),
            "gate.kasset",
            "open",
        ),
        (
            Project::new(&[("gate.kasset", &latched_door)]),
            "gate.kasset",
            "open",
        ),
        (by_hand, "gate.kasset", "open"),
        (
            Project::new(&[("gate.kasset", GATE), ("leaf.kasset", LEAF)]),
            "gate.kasset",
            "open",
        ),
    ];
    let mut said = Vec::new();
    for (project, name, motion) in &projects {
        let rest = project
            .model(name)
            .unwrap_or_else(|error| panic!("{error}"));
        let motion = motion_of(&rest, motion);
        let one = noted_with(project, name, (&rest, &motion), &mut Runs::new(1));
        let many = noted_with(project, name, (&rest, &motion), &mut Runs::new(8));
        assert_eq!(bits(&one), bits(&many), "{name}: {}", motion.name);
        said.push(one);
    }
    // Each says what it is there for.
    let wheel = said[1].as_ref().unwrap_or_else(|error| panic!("{error}"));
    assert!(wheel.times.len() > 200, "{}", wheel.times.len());
    match &said[2] {
        Err(Unnoted::Refused(what)) => assert!(what.contains("makes frame/lid jump"), "{what}"),
        other => panic!("{other:?}"),
    }
    match &said[3] {
        Err(Unnoted::Run { with, error }) => {
            assert_eq!(with, "open = 45");
            assert!(error.what.contains("stuck"), "{error}");
        }
        other => panic!("{other:?}"),
    }
    let by_hand = said[5].as_ref().unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(by_hand.stays.len(), 1);
}

/// A winch: its drum turns in its place, and its handle goes round on a crank, which takes many moments.
const WINCH: &str = "\
return ka.model({
	version = 1,
	settings = { ka.number('wound', 0, { min = 0, max = 1 }) },
	motions = {
		ka.motion('wind', 'wound', 0, 1, { seconds = 6 }),
		ka.motion('unwind', 'wound', 1, 0, { seconds = 3 }),
	},
	make = function(s)
		local drum = ka.part('drum', { ka.box(0.6, 0.3, 0.3) }):turn('x', s.wound * 1080)
		local handle = ka.part('handle', { ka.box(0.05, 0.2, 0.05) }):move(0, 0.3, 0):turn('x', s.wound * 1080)
		return ka.part('winch', { ka.part('frame', { ka.box(1, 0.5, 0.5) }), drum, handle:move(0.4, 0, 0) })
	end,
})
";

#[test]
fn the_way_back_runs_nothing_again() {
    let project = Project::new(&[("winch.kasset", WINCH)]);
    let rest = project.model("winch.kasset").unwrap();
    let count = AtomicUsize::new(0);
    let run = |asked: &Asked| {
        count.fetch_add(1, Ordering::Relaxed);
        project.model_with("winch.kasset", asked).0
    };
    let mut runs = Runs::new(8);
    let [wind, unwind] = ["wind", "unwind"].map(|name| motion_of(&rest, name));
    let noted = |motion: &Motion, runs: &mut Runs| {
        let noted = note(
            motion,
            &rest,
            &Asked::default(),
            &Stop::default(),
            runs,
            run,
        );
        noted.unwrap_or_else(|error| panic!("{}: {error}", motion.name))
    };
    let wound = noted(&wind, &mut runs);
    let ran = count.swap(0, Ordering::Relaxed);
    assert!(wound.times.len() > 20, "{}", wound.times.len());
    assert!(ran >= wound.times.len(), "{ran}");
    let back = noted(&unwind, &mut runs);
    assert_eq!(count.load(Ordering::Relaxed), 0);
    // What was run for the way there is what the way back would run alone.
    let alone = noted(&unwind, &mut Runs::new(1));
    assert_eq!(format!("{back:?}"), format!("{alone:?}"));
    assert_eq!(count.load(Ordering::Relaxed), ran);
    // Its moments are those of the way there, the other way.
    let there: Vec<u64> = wound.values.iter().rev().map(|it| it.to_bits()).collect();
    let values: Vec<u64> = back.values.iter().map(|it| it.to_bits()).collect();
    assert_eq!(values, there);
    assert_eq!(back.times.last(), Some(&3.0));
}

#[test]
fn a_movement_that_is_stopped_stops_all_its_runs() {
    // It is at rest at once, and never ends elsewhere but for a stop.
    let spins = frame("if s.open > 0 then while true do end end");
    let project = Project::new(&[("gate.kasset", &spins)]);
    let rest = project.model("gate.kasset").unwrap();
    let script = project.script("gate.kasset").unwrap();
    let stopped = || {
        let stop = Stop::default();
        let (running, most) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let run = |asked: &Asked| {
            let now = running.fetch_add(1, Ordering::SeqCst) + 1;
            most.fetch_max(now, Ordering::SeqCst);
            let made = model(
                &script,
                asked,
                &project.limits,
                &stop,
                &mut Files::default(),
            );
            running.fetch_sub(1, Ordering::SeqCst);
            made
        };
        let (noted, took) = thread::scope(|scope| {
            scope.spawn(|| {
                thread::sleep(Duration::from_millis(500));
                stop.stop();
            });
            let began = Instant::now();
            let noted = note(
                &rest.motions[0],
                &rest,
                &Asked::default(),
                &stop,
                &mut Runs::new(8),
                run,
            );
            (noted, began.elapsed())
        });
        assert_eq!(noted, Err(Unnoted::Stopped));
        // None waited for its time to be over.
        assert_eq!(running.load(Ordering::SeqCst), 0);
        assert!(took < project.limits.time / 2, "{took:?}");
        most.load(Ordering::SeqCst)
    };
    // Several were on their way, once the tests beside leave it a core. One core has none to leave.
    match cores() {
        1 => assert_eq!(stopped(), 1),
        _ => assert!((0..20).any(|_| stopped() > 1)),
    }
}

#[test]
fn a_movement_that_takes_too_long_is_still_said() {
    let leaf = "ka.part('leaf', { ka.box(1, 1, 0.04):move(0.5, 0, 0) }):turn('y', s.open)";
    let project = Project::new(&[(
        "gate.kasset",
        &frame(&format!("table.insert(things, {leaf})")),
    )]);
    let rest = project.model("gate.kasset").unwrap();
    // Each run takes long on a slow machine, whatever the threads it goes on.
    let run = |asked: &Asked| {
        let made = project.model_with("gate.kasset", asked).0;
        made.map(|mut made| {
            made.took.script = Duration::from_secs(25);
            made
        })
    };
    let noted = |threads| {
        note(
            &rest.motions[0],
            &rest,
            &Asked::default(),
            &Stop::default(),
            &mut Runs::new(threads),
            run,
        )
    };
    let one = noted(1);
    match &one {
        Err(Unnoted::TooLong(what)) => assert!(what.contains("is not noted in 60 s"), "{what}"),
        other => panic!("{other:?}"),
    }
    assert_eq!(noted(8), one);
}

#[test]
fn a_script_that_fails_at_one_value_says_the_same_error_each_time() {
    let gate = frame("if s.open > 30 then error('stuck at ' .. s.open) end").replace(
        "motions = { ka.motion('open', 'open', 0, 90, { seconds = 1 }) },",
        "motions = {
		ka.motion('open', 'open', 0, 90, { seconds = 1 }),
		ka.motion('close', 'open', 90, 0, { seconds = 1 }),
	},",
    );
    let project = Project::new(&[("gate.kasset", &gate)]);
    let rest = project.model("gate.kasset").unwrap();
    let [open, close] = ["open", "close"].map(|name| motion_of(&rest, name));
    let noted = |motion: &Motion, runs: &mut Runs| {
        noted_with(&project, "gate.kasset", (&rest, motion), runs)
    };
    let failed = |noted: Result<Noted, Unnoted>| match noted {
        Err(Unnoted::Run { with, error }) => (with, error),
        other => panic!("{other:?}"),
    };
    let (with, error) = failed(noted(&open, &mut Runs::new(1)));
    assert_eq!(with, "open = 45");
    assert!(error.what.contains("stuck at 45"), "{error}");
    let mut runs = Runs::new(8);
    assert_eq!(
        failed(noted(&open, &mut runs)),
        (with.clone(), error.clone())
    );
    // The way back fails at its start, which the way there ran already.
    let (back, back_error) = failed(noted(&close, &mut runs));
    assert_eq!(back, "open = 90");
    assert_eq!(failed(noted(&close, &mut Runs::new(1))), (back, back_error));
    assert_eq!(failed(noted(&open, &mut runs)), (with, error));
}

#[test]
fn a_run_that_took_too_long_is_run_again_for_another_movement() {
    let leaf = "ka.part('leaf', { ka.box(1, 1, 0.04):move(0.5, 0, 0) }):turn('y', s.open)";
    let gate = frame(&format!("table.insert(things, {leaf})")).replace(
        "motions = { ka.motion('open', 'open', 0, 90, { seconds = 1 }) },",
        "motions = {
		ka.motion('open', 'open', 0, 90, { seconds = 1 }),
		ka.motion('close', 'open', 90, 0, { seconds = 1 }),
	},",
    );
    let project = Project::new(&[("gate.kasset", &gate)]);
    let rest = project.model("gate.kasset").unwrap();
    let [open, close] = ["open", "close"].map(|name| motion_of(&rest, name));
    // The run at 45 is too long once, as on a machine that something else kept busy.
    let is_busy = AtomicBool::new(true);
    let run = |asked: &Asked| {
        let at = asked.settings.get("open");
        let is_at =
            matches!(at, Some(Given::Number(value)) if value.to_bits() == 45.0_f64.to_bits());
        if is_at && is_busy.swap(false, Ordering::Relaxed) {
            return Err(ScriptError {
                kind: ScriptErrorKind::TooLong,
                file: "gate.kasset".into(),
                line: None,
                what: "it takes longer than allowed".to_owned(),
                placed: None,
            });
        }
        project.model_with("gate.kasset", asked).0
    };
    let mut runs = Runs::new(1);
    let noted = |motion: &Motion, runs: &mut Runs| {
        note(
            motion,
            &rest,
            &Asked::default(),
            &Stop::default(),
            runs,
            run,
        )
    };
    match noted(&open, &mut runs) {
        Err(Unnoted::Run { with, error }) => {
            assert_eq!(with, "open = 45");
            assert_eq!(error.kind, ScriptErrorKind::TooLong);
        }
        other => panic!("{other:?}"),
    }
    // The way back runs it again, and it is not too long this time.
    let back = noted(&close, &mut runs);
    assert!(back.is_ok(), "{back:?}");
}
