//! A shape that only pulls: its line, its tube and what is refused, as `docs/ropes.md` says them.

mod common;

use std::collections::{BTreeMap, HashMap};

use kassets_core::glam::{DVec3, Vec3};
use kassets_core::matters::NotBroken;
use kassets_core::motions::Noted;
use kassets_core::ropes::along;
use kassets_core::solids::Rope;
use kassets_script::motions::{Runs, Unnoted, note};
use kassets_script::{Asked, Given, Made, ScriptErrorKind, Stop};

use common::{Project, assert_error, made};

#[track_caller]
fn made_well(make: &str) -> Made {
    made(make).unwrap_or_else(|error| panic!("{error}"))
}

/// The line of the rope of a part, by its path.
#[track_caller]
fn rope_of<'a>(made: &'a Made, path: &str) -> &'a Rope {
    let model = &made.reading.model;
    let part = (0..model.parts.len()).find(|&at| model.part_path(at) == path);
    let part = part.unwrap_or_else(|| panic!("no part {path}"));
    made.made_of.ropes[part]
        .as_deref()
        .unwrap_or_else(|| panic!("{path} is no rope"))
}

/// A part `stay` that holds this rope, in a part `mast`.
fn stay(rope: &str) -> String {
    format!("return ka.part('mast', {{ ka.part('stay', {{ {rope} }}) }})")
}

fn at(point: &[f64; 4]) -> DVec3 {
    DVec3::new(point[0], point[1], point[2])
}

/// The length of a line in straight steps.
fn steps_of(rope: &Rope) -> f64 {
    let steps = rope
        .line
        .windows(2)
        .map(|it| at(&it[0]).distance(at(&it[1])));
    steps.sum()
}

#[test]
fn a_taut_rope_goes_straight_from_point_to_point() {
    let made = made_well(&stay(
        "ka.rope({ { 0, 0, 0 }, { 3, 4, 0 } }, { width = 0.02 })",
    ));
    let rope = rope_of(&made, "mast/stay");
    assert_eq!(rope.width, 0.02);
    assert_eq!(rope.line.len(), 17);
    assert_eq!(rope.line[0], [0.0, 0.0, 0.0, 0.0]);
    assert_eq!(rope.line[16], [3.0, 4.0, 0.0, 5.0]);
    for (step, point) in rope.line.iter().enumerate() {
        let share = step as f64 / 16.0;
        let wanted = [3.0 * share, 4.0 * share, 0.0, 5.0 * share];
        for (is, wanted) in point.iter().zip(wanted) {
            assert!((is - wanted).abs() < 1e-6, "{point:?}, not {wanted}");
        }
    }
}

/// The parameter of the catenary through two points of one height, `far` apart, that is `length` long:
/// `far / 2 = a asinh(length / 2a)`.
fn catenary(far: f64, length: f64) -> f64 {
    let (mut low, mut high) = (1e-3, 1e3);
    for _ in 0..200 {
        let a = (low + high) / 2.0;
        // A larger one is flatter, and goes farther for the same length.
        if a * (length / (2.0 * a)).asinh() > far / 2.0 {
            high = a;
        } else {
            low = a;
        }
    }
    (low + high) / 2.0
}

#[test]
fn a_slack_rope_hangs_for_the_length_that_is_said() {
    let made = made_well(&stay(
        "ka.rope({ { 0, 0, 0 }, { 9.8, 0, 0 } }, { width = 0.02, length = 10 })",
    ));
    let rope = rope_of(&made, "mast/stay");
    let last = rope.line.last().unwrap();
    assert_eq!(*last, [9.8, 0.0, 0.0, 10.0]);
    // Each point is where the curve of that length has it, from its bottom, in the middle.
    let a = catenary(9.8, 10.0);
    for point in &rope.line {
        let from_bottom = point[3] - 5.0;
        let x = 4.9 + a * (from_bottom / a).asinh();
        let y = (a * a + from_bottom * from_bottom).sqrt() - a;
        let sag = a * (4.9 / a).cosh() - a;
        let wanted = [x, y - sag, 0.0];
        for (is, wanted) in point.iter().zip(wanted) {
            assert!((is - wanted).abs() < 1e-5, "{point:?}, not {wanted}");
        }
    }
    // It comes down by 0.86 m, and its steps are 0.25 mm from the curve at most.
    let lowest = rope.line.iter().map(|it| it[1]).fold(0.0, f64::min);
    assert!((-0.87..-0.85).contains(&lowest), "{lowest}");
    let steps = steps_of(rope);
    assert!((10.0 - 1e-3..10.0).contains(&steps), "{steps}");
    assert!(rope.line.len() > 17, "{}", rope.line.len());

    // Two ends of other heights.
    let made = made_well(&stay(
        "ka.rope({ { 0, 0, 0 }, { 4, 1, 0 } }, { width = 0.02, length = 5 })",
    ));
    let rope = rope_of(&made, "mast/stay");
    assert_eq!(*rope.line.last().unwrap(), [4.0, 1.0, 0.0, 5.0]);
    assert!(rope.line.iter().any(|it| it[1] < -0.5));
    let steps = steps_of(rope);
    assert!((5.0 - 1e-3..5.0).contains(&steps), "{steps}");
    let xs = rope.line.windows(2).all(|it| it[1][0] > it[0][0]);
    assert!(xs, "it goes one way across");
}

#[test]
fn a_rope_goes_through_each_of_its_points() {
    let cord = |length: &str| {
        let made = made_well(&stay(&format!(
            "ka.rope({{ {{ -3, 4, 0 }}, {{ 0, 3.6, 0 }}, {{ 3, 4, 0 }} }}, {{ width = 0.012, length = {length} }})"
        )));
        rope_of(&made, "mast/stay").clone()
    };
    let (one, list) = (cord("6.1"), cord("{ 3.03, 3.07 }"));
    for rope in [&one, &list] {
        let middle = rope.line.iter().find(|it| it[..3] == [0.0, 3.6, 0.0]);
        assert!(middle.is_some(), "{:?}", rope.line);
        assert_eq!(rope.line.last().unwrap()[..3], [3.0, 4.0, 0.0]);
        assert!((rope.line.last().unwrap()[3] - 6.1).abs() < 1e-9);
    }
    // One length is shared by the distances between the points, which are the same here.
    let middle = |rope: &Rope| {
        rope.line
            .iter()
            .find(|it| it[..3] == [0.0, 3.6, 0.0])
            .unwrap()[3]
    };
    assert!((middle(&one) - 3.05).abs() < 1e-9, "{}", middle(&one));
    assert!((middle(&list) - 3.03).abs() < 1e-9, "{}", middle(&list));
}

#[test]
fn a_rope_shorter_than_its_way_is_refused() {
    let refused = |make: &str, line: u32, what: &str| {
        let error = made(make).expect_err(make);
        assert_error(&error, ScriptErrorKind::Failed, Some(line), what);
    };
    let rope = |options: &str| {
        format!(
            "local cord = ka.rope({{ {{ 0, 0, 0 }}, {{ 3.03, 0, 0 }}, {{ 6.1, 0, 0 }} }}, {{ width = 0.01{options} }})\nreturn ka.part('cord', {{ cord }})"
        )
    };
    for (options, what) in [
        (
            ", length = 6",
            "ka.rope: it is 6 m long, and its points are 6.1 m apart: a rope only pulls, and is never shorter than its way",
        ),
        (
            ", length = { 2.9, 3.2 }",
            "ka.rope: it is 2.9 m long from point 1 to point 2, which are 3.03 m apart: a rope only pulls, and is never shorter than its way",
        ),
        (
            ", length = { 3.1, 3.1, 3.1 }",
            "ka.rope: it has 3 points and 3 lengths: give one for the whole, or 2, one from each point to the next",
        ),
    ] {
        refused(&rope(options), 2, what);
    }
    // Its bottom is what is too tight, however far apart its ends are.
    for rope in [
        "{ { 0, 0, 0 }, { 0.005, -1, 0 } }, { width = 0.01, length = 1.2 }",
        "{ { 0, 0, 0 }, { 0.05, 0, 0 } }, { width = 0.04, length = 2 }",
        "{ { 0, 3, 0 }, { 0.03, 0, 0 } }, { width = 0.02, length = 3.2 }",
        "{ { 0, 3, 0 }, { 0, 1, 0 } }, { width = 0.02, length = 2.1 }",
    ] {
        refused(
            &format!("local cord = ka.rope({rope})\nreturn ka.part('cord', {{ cord }})"),
            2,
            "ka.rope: from point 1 to point 2 it hangs in a fold narrower than itself: put them farther apart across, or say two points at the bottom, as far apart as it is wide",
        );
    }
    // Up over a hook and down, then right back.
    for last in ["{ 0.05, 0, 0 }", "{ 0, 0, 0 }"] {
        refused(
            &format!(
                "local cord = ka.rope({{ {{ 0, 0, 0 }}, {{ 0, 3, 0 }}, {last} }}, {{ width = 0.02 }})\nreturn ka.part('cord', {{ cord }})"
            ),
            2,
            "ka.rope: the line turns back at point 2: say two points there, as far apart as it is wide",
        );
    }
    for (done, what) in [
        (":warp(function(x, y, z) return x, y, z end)", ":warp"),
        (":cut({ 1, 0, 0 }, { 1, 0, 0 })", ":cut"),
        (":divided(0.1)", ":divided"),
    ] {
        let make = format!(
            "local cord = ka.rope({{ {{ 0, 0, 0 }}, {{ 3, 0, 0 }} }}, {{ width = 0.01 }})\nlocal done = cord{done}\nreturn ka.part('cord', {{ done }})"
        );
        let said = format!(
            "{what} is not for a rope, whose shape is that of its line: give its points and its length to ka.rope"
        );
        refused(&make, 3, &said);
    }
    refused(
        "local cord = ka.rope({ { 0, 0, 0 }, { 3, 0, 0 } }, { width = 0.01 })\nreturn ka.part('stay', { cord, ka.box(1, 1, 1) })",
        3,
        "the part \"stay\" holds a rope and another shape: give each its own part",
    );
    // Hostile numbers are refused, and not made.
    for options in [
        "width = 0.01, length = 1e30",
        "width = 0.01, length = 0/0",
        "width = 1e30",
    ] {
        let make = format!(
            "local cord = ka.rope({{ {{ 0, 0, 0 }}, {{ 3, 0, 0 }} }}, {{ {options} }})\nreturn ka.part('cord', {{ cord }})"
        );
        let error = made(&make).expect_err(options);
        let what = "from 0.00001 to 1000000 metres";
        assert_error(&error, ScriptErrorKind::Failed, Some(2), what);
    }
    let many = "local points = {}\nfor at = 1, 1000000 do points[at] = { at, 0, 0 } end\nreturn ka.part('cord', { ka.rope(points, { width = 0.01 }) })";
    let error = made(many).expect_err("a million points");
    assert_eq!(error.kind, ScriptErrorKind::TooMuchMemory, "{error:?}");
}

/// The corners of a mesh, each once.
fn corners_of(made: &Made, path: &str) -> Vec<Vec3> {
    let model = &made.reading.model;
    let part = (0..model.parts.len()).find(|&at| model.part_path(at) == path);
    let mesh = &model.meshes[model.parts[part.unwrap()].mesh.unwrap()];
    let mut seen: BTreeMap<[u32; 3], Vec3> = BTreeMap::new();
    for surface in &mesh.surfaces {
        for corner in &surface.positions {
            seen.insert(corner.to_array().map(f32::to_bits), *corner);
        }
    }
    seen.into_values().collect()
}

#[test]
fn the_mesh_of_a_rope_has_a_ring_on_each_point_of_its_line() {
    let made = made_well(&stay(
        "ka.rope({ { 0, 0, 0 }, { 1, 0.5, 0.3 }, { 2.5, 0.2, 0 } }, { width = 0.01, length = 3 })",
    ));
    let rope = rope_of(&made, "mast/stay");
    let corners = corners_of(&made, "mast/stay");
    let mut rings: HashMap<usize, usize> = HashMap::new();
    let ends = [at(&rope.line[0]), at(rope.line.last().unwrap())];
    for corner in &corners {
        let corner = corner.as_dvec3();
        if ends.iter().any(|end| end.distance(corner) < 1e-5) {
            continue;
        }
        let nearest = (0..rope.line.len()).min_by(|a, b| {
            let far = |at_point: usize| at(&rope.line[at_point]).distance(corner);
            far(*a).total_cmp(&far(*b))
        });
        let nearest = nearest.unwrap();
        let point = at(&rope.line[nearest]);
        // At the point of the script it is cut across the corner: it is as wide on both sides of it.
        let ways = match rope.line[nearest][..3] == [1.0, 0.5, 0.3] {
            true => vec![nearest - 1, nearest + 1],
            false => Vec::new(),
        };
        let mut fars: Vec<f64> = (ways.into_iter())
            .map(|beside| (at(&rope.line[beside]) - point).normalize())
            .map(|way| (corner - point).cross(way).length())
            .collect();
        if fars.is_empty() {
            fars.push(point.distance(corner));
        }
        assert!(
            fars.iter().all(|far| (far - 0.005).abs() < 1e-5),
            "{corner} is {fars:?} from its point"
        );
        *rings.entry(nearest).or_default() += 1;
    }
    assert_eq!(rings.len(), rope.line.len());
    let sides: Vec<usize> = rings.values().copied().collect();
    assert!(
        sides
            .iter()
            .all(|it| *it == sides[0] && *it >= 8 && it % 4 == 0),
        "{sides:?}"
    );

    // It is closed: each side of a triangle is that of another one, the other way.
    let model = &made.reading.model;
    let mesh = model.parts.iter().find_map(|it| it.mesh).unwrap();
    let mut sides: HashMap<([u32; 3], [u32; 3]), i64> = HashMap::new();
    for surface in &model.meshes[mesh].surfaces {
        let key = |corner: u32| {
            surface.positions[corner as usize]
                .to_array()
                .map(f32::to_bits)
        };
        for [a, b, c] in surface.triangles.iter().copied() {
            for (from, to) in [(a, b), (b, c), (c, a)] {
                let (from, to) = (key(from), key(to));
                let (low, high, way) = if from < to {
                    (from, to, 1)
                } else {
                    (to, from, -1)
                };
                *sides.entry((low, high)).or_default() += way;
            }
        }
    }
    assert!(sides.values().all(|it| *it == 0));
}

/// What a closed mesh holds, in cubic metres.
fn volume_of(made: &Made) -> f64 {
    let model = &made.reading.model;
    let surfaces = model.meshes.iter().flat_map(|mesh| &mesh.surfaces);
    let volumes = surfaces.flat_map(|surface| {
        surface.triangles.iter().map(|triangle| {
            let [a, b, c] = triangle.map(|it| surface.positions[it as usize].as_dvec3());
            a.dot(b.cross(c)) / 6.0
        })
    });
    volumes.sum()
}

#[test]
fn a_rope_that_turns_at_a_point_keeps_its_width() {
    // Over a beam as wide as the rope, as the refusal of a turn right back says to write it.
    let made = made_well(&stay(
        "ka.rope({ { 0, 0, 0 }, { 0, 3, 0 }, { 0.3, 3, 0 }, { 0.3, 0, 0 } }, { width = 0.3 })",
    ));
    let axes = [
        (DVec3::ZERO, DVec3::Y),
        (DVec3::new(0.0, 3.0, 0.0), DVec3::X),
        (DVec3::new(0.3, 0.0, 0.0), DVec3::Y),
    ];
    let corners = corners_of(&made, "mast/stay");
    let ends = [DVec3::ZERO, DVec3::new(0.3, 0.0, 0.0)];
    for corner in corners.iter().map(|it| it.as_dvec3()) {
        if ends.iter().any(|end| end.distance(corner) < 1e-5) {
            continue;
        }
        let fars = axes.map(|(point, way)| (corner - point).cross(way).length());
        assert!(
            fars.iter().any(|far| (far - 0.15).abs() < 1e-5),
            "{corner} is {fars:?} from the middle of the rope"
        );
    }
    // The outside of the first turn goes to its corner.
    let outside = Vec3::new(-0.15, 3.15, 0.0);
    assert!(corners.iter().any(|it| it.distance(outside) < 1e-5));
    // No face goes past another one: it holds what a straight one of that length does.
    let round = std::f64::consts::PI * 0.15 * 0.15 * 6.3;
    let share = volume_of(&made) / round;
    assert!((0.99..1.0).contains(&share), "{share}");
}

#[test]
fn a_rope_goes_straight_down() {
    for (from, to) in [(3, 1), (1, 3)] {
        let made = made_well(&stay(&format!(
            "ka.rope({{ {{ 0, {from}, 0 }}, {{ 0, {to}, 0 }} }}, {{ width = 0.02 }})"
        )));
        let rope = rope_of(&made, "mast/stay");
        assert_eq!(rope.line.len(), 17);
        assert_eq!(rope.line[16], [0.0, f64::from(to), 0.0, 2.0]);
        let corners = corners_of(&made, "mast/stay");
        for corner in &corners {
            let far = f64::from(corner.x).hypot(f64::from(corner.z));
            // The middle of each end is there too.
            assert!(far < 1e-5 || (far - 0.01).abs() < 1e-5, "{corner}");
        }
        // It is as wide along both axes.
        for side in [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z] {
            let widest = corners.iter().map(|it| it.dot(side)).fold(0.0, f32::max);
            assert!((widest - 0.01).abs() < 1e-5, "{side}: {widest}");
        }
    }
}

#[test]
fn a_steep_rope_whose_bottom_is_past_its_end_has_the_steps_it_needs() {
    let made = made_well(&stay(
        "ka.rope({ { 0, 10, 0 }, { 1, 0, 0 } }, { width = 0.02, length = 10.06 })",
    ));
    let rope = rope_of(&made, "mast/stay");
    // It goes down all the way.
    assert!(rope.line.windows(2).all(|it| it[1][1] < it[0][1]));
    assert_eq!(*rope.line.last().unwrap(), [1.0, 0.0, 0.0, 10.06]);
    let steps = steps_of(rope);
    assert!((10.06 - 1e-3..10.06).contains(&steps), "{steps}");
    // By where it bends the most on its way, and not by the bottom that it never reaches.
    assert_eq!(rope.line.len(), 65);
}

#[test]
fn a_rope_with_both_ends_at_one_place_has_two_places_there() {
    let made = made_well(&stay(
        "ka.rope({ { 0, 3, 0 }, { 1, 3, 0 }, { 1, 2, 0 }, { 0, 3, 0 } }, { width = 0.02 })",
    ));
    let rope = rope_of(&made, "mast/stay");
    let length = rope.line.last().unwrap()[3];
    assert!((length - (2.0 + 2.0_f64.sqrt())).abs() < 1e-6, "{length}");
    let found = along(rope, [0.0, 3.0, 0.0]);
    assert_eq!(found.metres, 0.0);
    let also = found.also.expect("its other end");
    assert!((also - length).abs() < 1e-9, "{also}");
}

#[test]
fn the_metres_of_a_rope_are_rounded_as_its_places() {
    let made = made_well(&stay(
        "ka.rope({ { 0, 0, 0 }, { math.cos(math.rad(37)), 1, 0 }, { 2, 0, 0 } }, { width = 0.02, length = 3 })",
    ));
    for point in &rope_of(&made, "mast/stay").line {
        for number in point {
            assert_eq!(*number, (number * 1e6).round() / 1e6, "{point:?}");
        }
    }
}

#[test]
fn a_setting_that_moves_an_end_makes_the_line_again() {
    let script = "return ka.model({
	version = 1,
	settings = { ka.length('reach', 3, { min = 1, max = 5 }) },
	make = function(s)
		local cord = ka.rope({ { 0, 3, 0 }, { s.reach, 0, 0 } }, { width = 0.02, length = 5 })
		return ka.part('mast', { ka.part('stay', { cord }) })
	end,
})";
    let project = Project::new(&[("mast.kasset", script)]);
    let with = |reach: f64| {
        let mut asked = Asked::default();
        asked
            .settings
            .insert("reach".to_owned(), Given::Number(reach));
        project.model_with("mast.kasset", &asked).0
    };
    let (near, far) = (with(3.0).unwrap(), with(4.0).unwrap());
    let (near, far) = (rope_of(&near, "mast/stay"), rope_of(&far, "mast/stay"));
    assert_eq!(near.line.last().unwrap()[3], 5.0);
    assert_eq!(far.line.last().unwrap()[3], 5.0);
    assert_ne!(near.line, far.line);
    assert_eq!(far.line.last().unwrap()[..3], [4.0, 0.0, 0.0]);
    // Past its length, it is an error at that value.
    let error = with(4.5).unwrap_err();
    assert!(error.what.contains("a rope only pulls"), "{error}");
}

#[test]
fn a_rope_is_never_broken_into_pieces() {
    let made = made_well(
        "local wire = ka.matter('wire', { pieces = 0.1 })
return ka.part('mast', { ka.part('stay', { ka.rope({ { 0, 0, 0 }, { 3, 0, 0 } }, { width = 0.02 }) }, { matter = wire }) })",
    );
    let model = &made.reading.model;
    let part = (0..model.parts.len()).find(|&at| model.part_path(at) == "mast/stay");
    assert_eq!(
        made.made_of.not_broken[part.unwrap()],
        Some(NotBroken::Rope)
    );
}

/// Notes the only movement of a script.
#[track_caller]
fn noted(script: &str) -> Result<Noted, Unnoted> {
    let project = Project::new(&[("gate.kasset", script)]);
    let rest = project
        .model("gate.kasset")
        .unwrap_or_else(|error| panic!("{error}"));
    let run = |asked: &Asked| project.model_with("gate.kasset", asked).0;
    note(
        &rest.motions[0],
        &rest,
        &Asked::default(),
        &Stop::default(),
        &mut Runs::new(1),
        run,
    )
}

#[test]
fn a_movement_that_changes_a_rope_is_refused() {
    let gate = |rope_end: &str| {
        format!(
            "return ka.model({{
	version = 1,
	settings = {{ ka.angle('open', 0, {{ min = 0, max = 90 }}) }},
	motions = {{ ka.motion('open', 'open', 0, 90, {{ seconds = 1 }}) }},
	make = function(s)
		local leaf = ka.part('leaf', {{ ka.box(1, 1, 0.04):move(0.5, 0, 0) }}):turn('y', -s.open)
		local hose = ka.rope({{ {{ 0, 2, 0 }}, {rope_end} }}, {{ width = 0.02, length = 3 }})
		return ka.part('frame', {{ leaf, ka.part('hose', {{ hose }}) }})
	end,
}})"
        )
    };
    // The door pulls its end.
    let pulled = gate("{ math.cos(math.rad(s.open)), 0.5, math.sin(math.rad(s.open)) }");
    let said = match noted(&pulled) {
        Err(Unnoted::Refused(what)) => what,
        other => panic!("it is not refused: {other:?}"),
    };
    assert_eq!(
        said,
        "the movement open pulls the rope frame/hose at open = 22.5: a movement that changes a rope is not noted yet. Hold the rope to parts that it does not move"
    );
    // One that the movement does not change is let through.
    assert!(noted(&gate("{ 1, 0.5, 0 }")).is_ok());
}

#[test]
fn what_ties_a_rope_stays_along_a_movement() {
    // A build says the ties of a rope at rest, for a game to hang it from: they are not to go on the way.
    let gate = |tie: &str| {
        format!(
            "return ka.model({{
	version = 1,
	settings = {{ ka.angle('open', 0, {{ min = 0, max = 90 }}) }},
	motions = {{ ka.motion('open', 'open', 0, 90, {{ seconds = 1 }}) }},
	make = function(s)
		local parts = {{ ka.part('leaf', {{ ka.box(1, 1, 0.04):move(0.5, 0, 0) }}):turn('y', -s.open) }}
		table.insert(parts, ka.part('cord', {{ ka.rope({{ {{ 0, 2, 0 }}, {{ 0, 1, 0 }} }}, {{ width = 0.02 }}) }}))
		if s.open == 0 then table.insert(parts, ka.point('tie'):move(0, 2, 0){tie}) end
		return ka.part('frame', parts)
	end,
}})"
        )
    };
    let said = match noted(&gate(":anchors('cord')")) {
        Err(Unnoted::Refused(what)) => what,
        other => panic!("it is not refused: {other:?}"),
    };
    assert_eq!(said, "the movement open makes frame/tie go at open = 22.5");
    assert!(noted(&gate(":anchors('leaf')")).is_ok());
}

#[test]
fn a_part_that_comes_before_a_rope_does_not_pull_it() {
    let gate = "return ka.model({
	version = 1,
	settings = { ka.angle('open', 0, { min = 0, max = 90 }) },
	motions = { ka.motion('open', 'open', 0, 90, { seconds = 1 }) },
	make = function(s)
		local parts = { ka.part('leaf', { ka.box(1, 1, 0.04):move(0.5, 0, 0) }):turn('y', -s.open) }
		if s.open > 45 then
			table.insert(parts, ka.part('catch', { ka.box(0.1, 0.1, 0.1) }))
		end
		table.insert(parts, ka.part('hose', { ka.rope({ { 0, 2, 0 }, { 1, 0.5, 0 } }, { width = 0.02 }) }))
		return ka.part('frame', parts)
	end,
})";
    let said = match noted(gate) {
        Err(Unnoted::Refused(what)) => what,
        other => panic!("it is not refused: {other:?}"),
    };
    assert_eq!(
        said,
        "the movement open makes frame/catch come at open = 67.5"
    );
}
