//! The shapes that a run leaves for the next one: they are not made again, and the model is still that
//! of a script that is run from nothing, whatever its functions remember themselves.

mod common;

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use common::{Project, png};
use kassets_core::report::FindingKind;
use kassets_core::solids::{Budget, Detail};
use kassets_script::{
    Asked, Files, Given, Made, Remembered, ScriptError, ScriptErrorKind, Stop, Took, model_after,
};

type Answer = (Result<Made, ScriptError>, Files);

/// A hand that moves the settings of `main.kasset`.
struct Hand {
    project: Project,
    remembered: Remembered,
}

impl Hand {
    fn new(scripts: &[(&str, &str)]) -> Self {
        Self {
            project: Project::new(scripts),
            remembered: Remembered::default(),
        }
    }

    fn moves(&self, asked: &Asked) -> Answer {
        let mut files = Files::default();
        let script = self.project.script("main.kasset").unwrap();
        let (limits, stop) = (&self.project.limits, Stop::default());
        let made = model_after(&script, asked, limits, &stop, &mut files, &self.remembered);
        (made, files)
    }

    /// The same, once it is known to be what a run from nothing gives: the model, the lines, what is said of
    /// it, the files, or the error.
    #[track_caller]
    fn moves_well(&self, asked: &Asked) -> Result<Made, ScriptError> {
        let after = self.moves(asked);
        let alone = self.project.model_with("main.kasset", asked);
        let (after_said, alone_said) = (said(&after), said(&alone));
        if after_said != alone_said {
            let pairs = after_said.chars().zip(alone_said.chars());
            let at = pairs.take_while(|(one, other)| one == other).count();
            let near = |text: &str| -> String {
                text.chars().skip(at.saturating_sub(80)).take(160).collect()
            };
            let (after, alone) = (near(&after_said), near(&alone_said));
            panic!("{:?}: {after}\nand from nothing: {alone}", asked.settings);
        }
        after.0
    }
}

/// All of an answer but the time that it took.
fn said((made, files): &Answer) -> String {
    let made = made.clone().map(|made| Made {
        took: Took::default(),
        ..made
    });
    format!("{made:?} {files:?}")
}

fn with(settings: &[(&str, f64)]) -> Asked {
    let settings = settings.iter();
    let settings = settings.map(|(name, value)| ((*name).to_owned(), Given::Number(*value)));
    Asked {
        settings: settings.collect::<BTreeMap<_, _>>(),
        ..Asked::default()
    }
}

/// How wide each mesh of a model is, in the order of the model.
fn widths(made: &Made) -> Vec<f32> {
    let meshes = made.reading.model.meshes.iter();
    let widths = meshes.map(|mesh| {
        let points = mesh.surfaces.iter().flat_map(|it| &it.positions);
        let most = points.map(|at| at.x).fold(f32::MIN, f32::max);
        most * 2.0
    });
    widths.collect()
}

const CHAIR: &str = "return ka.model({ version = 1,
    settings = {
        ka.angle('lean', 10, { min = 0, max = 40 }),
        ka.length('back', 0.5, { min = 0.2, max = 1 }),
    },
    make = function(s)
        local wheel = ka.turned({ { 0, 0 }, { 0.3, 0, 0.01 }, { 0.3, 0.05, 0.01 }, { 0, 0.05 } })
        return ka.part('chair', {
            ka.part('wheel', { wheel }):turn('z', 90):move(0.4, 0.3, 0),
            ka.part('back', { ka.box(0.8, s.back, 0.05) }):turn('x', -s.lean),
        })
    end })";

#[test]
fn a_wheel_is_not_made_again_when_the_back_leans() {
    let hand = Hand::new(&[("main.kasset", CHAIR)]);
    hand.moves_well(&Asked::default()).unwrap();
    assert_eq!(hand.remembered.made(), 2, "the wheel and the back");
    hand.moves_well(&with(&[("lean", 25.0)])).unwrap();
    assert_eq!(hand.remembered.made(), 2, "one leans, and none changed");
    hand.moves_well(&with(&[("back", 0.7)])).unwrap();
    assert_eq!(hand.remembered.made(), 3, "the back alone");
    hand.moves_well(&Asked::default()).unwrap();
    assert_eq!(hand.remembered.made(), 3, "the first one is still known");
}

#[test]
fn a_part_that_did_not_change_is_not_laid_again() {
    let hand = Hand::new(&[("main.kasset", CHAIR)]);
    hand.moves_well(&Asked::default()).unwrap();
    assert_eq!(hand.remembered.laid(), 2, "the wheel and the back");
    hand.moves_well(&with(&[("lean", 25.0)])).unwrap();
    assert_eq!(
        hand.remembered.laid(),
        2,
        "a part that leans is laid as it was"
    );
    hand.moves_well(&with(&[("back", 0.7)])).unwrap();
    assert_eq!(hand.remembered.laid(), 3, "the back alone");
    hand.moves_well(&Asked::default()).unwrap();
    assert_eq!(hand.remembered.laid(), 3, "the first one is still known");
}

const CRATE: &str = "return ka.model({ version = 1,
    settings = {
        ka.length('width', 0.6, { min = 0.2, max = 2 }),
        ka.length('round', 0.004, { min = 0, max = 0.01 }),
    },
    make = function(s)
        local wood = ka.material('wood', { tint = '#8a6a4a' })
        local dark = ka.material('dark', { tint = '#3a2a1a' })
        local board = ka.box(s.width, 0.02, 0.4, { round = s.round }):paint(wood)
        local post = ka.turned({ { 0, 0 }, { 0.02, 0 }, { 0.02, 0.4 }, { 0, 0.4 } }):paint(dark)
        return ka.part('crate', {
            board,
            board:cut({ 0.05, 0, 0 }, { 1, 0, 0.2 }, { inside = dark }):move(0, 0.4, 0),
            post:move(-s.width / 2, 0, 0),
            post:move(s.width / 2, 0, 0),
        })
    end })";

const LAMP: &str = "return ka.model({ version = 1,
    settings = {
        ka.number('bend', 0.1, { min = 0, max = 1 }),
        ka.whole('sides', 12, { min = 3, max = 40 }),
    },
    make = function(s)
        local mast = ka.box(0.05, 2, 0.05):divided(0.2):warp(function(x, y, z)
            return x + s.bend * y * y, y, z
        end)
        local plate = ka.extruded(ka.ring(0.4, 0.4, 0, { sides = s.sides }), 0.02, {
            holes = { ka.ring(0.1, 0.1, 0, { sides = 8 }) },
        })
        local arm = ka.swept({ { 0, 0, 0 }, { 0, 0.5, 0, 0.1 }, { 0.5, 0.5, 0 } }, {
            side = { 0, 0, 1 }, width = { 0.04, 0.02 }, height = 0.04, round = 0.01, ends = 0.005,
        })
        local shade = ka.skin({ ka.ring(0.3, 0.3, 0), ka.ring(0.1, 0.1, 0.2) }, { open = 'start' })
        return ka.part('lamp', {
            ka.part('mast', { mast }),
            ka.part('plate', { plate }):mirror('x'),
            ka.part('head', { arm, shade:move(0.5, 0.3, 0) }):move(0, 1, 0),
        })
    end })";

const YARD: &str = "local crate = require('./crate.kasset')
local lamp = require('./lamp.kasset')
return ka.model({ version = 1,
    settings = {
        ka.whole('crates', 3, { min = 0, max = 9 }),
        ka.length('width', 0.6, { min = 0.2, max = 2 }),
        ka.number('bend', 0.1, { min = 0, max = 1 }),
        ka.whole('sides', 12, { min = 3, max = 40 }),
        ka.angle('open', 0, { min = 0, max = 90 }),
    },
    make = function(s)
        local all = { lamp:make({ bend = s.bend, sides = s.sides }) }
        for at = 1, s.crates do
            local round = if at % 2 == 0 then 0 else 0.004
            table.insert(all, crate:make({ width = s.width, round = round }):move(at, 0, 0))
        end
        table.insert(all, ka.part('gate', { ka.box(1, 2, 0.04) }):turn('y', s.open))
        return ka.part('yard', all)
    end })";

#[test]
fn the_model_is_that_of_one_made_from_nothing() {
    let hand = Hand::new(&[
        ("main.kasset", YARD),
        ("crate.kasset", CRATE),
        ("lamp.kasset", LAMP),
    ]);
    let moves: [(&str, &[f64]); 6] = [
        ("open", &[0.0, 30.0, 60.0, 90.0]),
        ("width", &[0.6, 0.7, 0.8, 0.6]),
        ("crates", &[0.0, 5.0, 2.0]),
        ("bend", &[0.0, 0.3, 0.1]),
        ("sides", &[3.0, 13.0, 40.0, 12.0]),
        ("open", &[45.0, 0.0]),
    ];
    // Each setting stays where the hand left it, as another one moves.
    let mut settings: Vec<(&str, f64)> = Vec::new();
    for (name, values) in moves {
        for &value in values {
            settings.retain(|(it, _)| *it != name);
            settings.push((name, value));
            hand.moves_well(&with(&settings)).unwrap();
        }
    }
    let made = hand.remembered.made();
    hand.moves_well(&with(&settings)).unwrap();
    assert_eq!(hand.remembered.made(), made, "nothing moved");
}

/// Twice the same call, and two models: what a function holds between its calls is not seen from outside.
#[test]
fn a_make_that_counts_its_calls_gives_another_model_each_time() {
    let hand = Hand::new(&[(
        "main.kasset",
        "local count = 0
        local crate = ka.model({ version = 1, make = function()
            count += 1
            return ka.part('crate', { ka.box(count, 1, 1) })
        end })
        return ka.model({ version = 1, make = function()
            return ka.part('yard', { crate:make({}), crate:make({}) })
        end })",
    )]);
    for _ in 0..2 {
        let made = hand.moves_well(&Asked::default()).unwrap();
        assert_eq!(widths(&made), [1.0, 2.0]);
    }
}

/// What two models share through a module.
#[test]
fn a_table_of_a_module_that_changes_gives_another_model() {
    let hand = Hand::new(&[
        ("shared.luau", "return { placed = {} }"),
        (
            "crate.kasset",
            "local shared = require('./shared')
            return ka.model({ version = 1, make = function()
                table.insert(shared.placed, 'crate')
                return ka.part('crate', { ka.box(#shared.placed, 1, 1) })
            end })",
        ),
        (
            "main.kasset",
            "local shared = require('./shared')
            local crate = require('./crate.kasset')
            return ka.model({ version = 1,
                settings = { ka.whole('before', 0, { min = 0, max = 9 }) },
                make = function(s)
                    for _ = 1, s.before do table.insert(shared.placed, 'lamp') end
                    return ka.part('yard', { crate:make({}) })
                end })",
        ),
    ]);
    for (before, width) in [(0.0, 1.0), (2.0, 3.0), (0.0, 1.0)] {
        let made = hand.moves_well(&with(&[("before", before)])).unwrap();
        assert_eq!(widths(&made), [width]);
    }
}

#[test]
fn chance_goes_on_from_one_make_to_the_next() {
    let hand = Hand::new(&[(
        "main.kasset",
        "local crate = ka.model({ version = 1, make = function()
            return ka.part('crate', { ka.box(1 + math.random(), 1, 1) })
        end })
        return ka.model({ version = 1,
            settings = { ka.whole('before', 0, { min = 0, max = 9 }) },
            make = function(s)
                for _ = 1, s.before do math.random() end
                return ka.part('yard', { crate:make({}), crate:make({}) })
            end })",
    )]);
    let first = widths(&hand.moves_well(&Asked::default()).unwrap());
    assert_ne!(first[0], first[1]);
    let later = hand.moves_well(&with(&[("before", 1.0)])).unwrap();
    assert_eq!(widths(&later)[0], first[1], "one was taken before");
}

#[test]
fn a_file_that_is_saved_gives_its_new_numbers() {
    let hand = Hand::new(&[
        ("sizes.luau", "return { width = 1 }"),
        (
            "main.kasset",
            "local sizes = require('./sizes')
            return ka.model({ version = 1, make = function()
                return ka.part('crate', { ka.box(sizes.width, 1, 1) })
            end })",
        ),
    ]);
    for width in [1.0_f32, 2.0, 1.0] {
        let text = format!("return {{ width = {width} }}");
        hand.project.write("sizes.luau", text.as_bytes());
        let made = hand.moves_well(&Asked::default()).unwrap();
        assert_eq!(widths(&made), [width]);
    }
}

#[test]
fn a_light_shape_is_not_taken_for_a_fine_one() {
    let hand = Hand::new(&[("main.kasset", CHAIR)]);
    let triangles = |detail| {
        let asked = Asked {
            detail,
            ..Asked::default()
        };
        let made = hand.moves_well(&asked).unwrap();
        let meshes = made.reading.model.meshes.iter();
        meshes.map(|mesh| mesh.triangle_count()).sum::<usize>()
    };
    let fine = triangles(Detail::Fine);
    assert!(triangles(Detail::Light) < fine);
    assert_eq!(triangles(Detail::Fine), fine);
}

/// A rim that rolls in and goes back out under itself.
#[test]
fn a_skin_that_is_not_sure_of_its_side_says_it_each_time() {
    let hand = Hand::new(&[(
        "main.kasset",
        "return ka.model({ version = 1, make = function()
            local rings = {}
            for _, at in { { 1, 0.5 }, { 0.9, 0.52 }, { 0.7, 0.48 }, { 0.65, 0.45 }, { 0.7, 0.42 }, { 0.96, 0.43 } } do
                table.insert(rings, ka.ring(2 * at[1], 2 * at[1], at[2], { sides = 24 }))
            end
            return ka.part('rim', { ka.skin(rings, { open = 'both' }) })
        end })",
    )]);
    for _ in 0..2 {
        let made = hand.moves_well(&Asked::default()).unwrap();
        let findings = made.reading.findings.iter();
        let said: Vec<_> = findings.map(|it| (it.kind, &*it.place)).collect();
        assert_eq!(said, [(FindingKind::SideNotSure, "main.kasset:6")]);
    }
    assert_eq!(hand.remembered.made(), 1);
}

/// Each thing that a function is given, changed alone: a key that forgets it gives the shape of before.
#[test]
fn a_shape_is_made_again_for_each_thing_that_it_is_given() {
    const BOX: &str = "ka.box(1, 2, 3, { round = 0.1 })";
    const TURNED: &str =
        "ka.turned({ { 0, 0 }, { 0.3, 0, 0.01 }, { 0.3, 0.2, 0.01 }, { 0, 0.2 } }, { sides = 12 })";
    const SWEPT: &str = "ka.swept({ { 0, 0, 0 }, { 0, 0.5, 0, 0.1 }, { 0.5, 0.5, 0 } }, {
        side = { 0, 0, 1 }, width = { 0.04, 0.02 }, height = 0.04, round = 0.005, ends = 0.005 })";
    const EXTRUDED: &str =
        "ka.extruded({ { 0, 0, 0 }, { 1, 0, 0 }, { 1, 0, 1 }, { 0, 0, 1 } }, 0.2, {
        holes = { { { 0.4, 0, 0.4 }, { 0.6, 0, 0.4 }, { 0.6, 0, 0.6 } } }, round = 0.01 })";
    const SKIN: &str =
        "ka.skin({ ka.ring(1, 1, 0, { sides = 8 }), ka.ring(0.8, 0.8, 1, { sides = 8 }) }, {
        open = 'start', flip = false })";
    // The function, the entry, its shape, and what is written in place of what.
    let cases = [
        ("box", "width", BOX, "(1,", "(1.5,"),
        ("box", "height", BOX, " 2,", " 2.5,"),
        ("box", "depth", BOX, " 3,", " 3.5,"),
        ("box", "round", BOX, "= 0.1", "= 0.2"),
        (
            "turned",
            "points",
            TURNED,
            "{ 0.3, 0, 0.01 }",
            "{ 0.4, 0, 0.01 }",
        ),
        (
            "turned",
            "points",
            TURNED,
            "{ 0.3, 0.2, 0.01 }",
            "{ 0.3, 0.25, 0.01 }",
        ),
        (
            "turned",
            "points",
            TURNED,
            "{ 0.3, 0, 0.01 }",
            "{ 0.3, 0, 0.02 }",
        ),
        ("turned", "sides", TURNED, "sides = 12", "sides = 6"),
        ("turned", "sides", TURNED, "sides = 12", ""),
        (
            "swept",
            "points",
            SWEPT,
            "{ 0.5, 0.5, 0 }",
            "{ 0.6, 0.5, 0 }",
        ),
        ("swept", "points", SWEPT, "{ 0, 0, 0 }", "{ 0, -0.1, 0 }"),
        (
            "swept",
            "points",
            SWEPT,
            "{ 0.5, 0.5, 0 }",
            "{ 0.5, 0.5, 0.1 }",
        ),
        ("swept", "points", SWEPT, "0, 0.1 }", "0, 0.05 }"),
        ("swept", "side", SWEPT, "{ 0, 0, 1 }", "{ 0, 0.1, 1 }"),
        ("swept", "width", SWEPT, "0.02 }", "0.03 }"),
        ("swept", "height", SWEPT, "height = 0.04", "height = 0.03"),
        ("swept", "round", SWEPT, "round = 0.005", "round = 0.008"),
        ("swept", "ends", SWEPT, "ends = 0.005", "ends = 0.008"),
        ("extruded", "ring", EXTRUDED, "{ 1, 0, 1 }", "{ 1.2, 0, 1 }"),
        ("extruded", "height", EXTRUDED, "0.2, {", "0.3, {"),
        (
            "extruded",
            "holes",
            EXTRUDED,
            "{ 0.6, 0, 0.6 }",
            "{ 0.7, 0, 0.6 }",
        ),
        (
            "extruded",
            "round",
            EXTRUDED,
            "round = 0.01",
            "round = 0.02",
        ),
        ("skin", "rings", SKIN, "0.8, 0.8", "0.7, 0.8"),
        ("skin", "open", SKIN, "'start'", "'both'"),
        ("skin", "flip", SKIN, "flip = false", "flip = true"),
    ];
    for (function, entry, shape, from, to) in cases {
        let hand = Hand::new(&[]);
        let other = shape.replacen(from, to, 1);
        assert_ne!(other, shape, "{function}, {entry}: {from} is not there");
        for shape in [shape, &other, shape] {
            let text = format!(
                "return ka.model({{ version = 1, make = function()
                    return ka.part('it', {{ {shape} }}) end }})"
            );
            hand.project.write("main.kasset", text.as_bytes());
            hand.moves_well(&Asked::default()).unwrap();
        }
        assert_eq!(hand.remembered.made(), 2, "{function}, {entry}: {to}");
    }
    // An option that is added has its case.
    for name in ["box", "turned", "swept", "extruded", "skin"] {
        let mut all = kassets_script::api::FUNCTIONS.iter();
        let of = all.find(|it| it.on == kassets_script::api::On::Ka && it.name == name);
        for entry in of.unwrap().entries() {
            let is_held = cases.iter().any(|it| (it.0, it.1) == (name, entry.name));
            assert!(
                is_held,
                "ka.{name} takes {:?}, and no case changes it",
                entry.name
            );
        }
    }
}

/// Each thing that a mesh is laid from, changed alone, with how many are laid then in all: one that is not
/// known again is not counted.
#[test]
fn a_part_is_laid_again_for_each_thing_that_it_is_laid_from() {
    const PART: &str = "ka.part('crate', {
        ka.box(1, 2, 3):move(0, 1, 0):paint(wood),
        ka.box(1, 1, 1):move(0, 3, 0):paint(wood),
        ka.box(1, 1, 1):move(0, 5, 0):paint(iron),
    })";
    // What is changed, in place of what, and by what.
    let cases = [
        ("the name", "'crate'", "'chest'", 2),
        ("a shape", "ka.box(1, 2, 3)", "ka.box(1, 2, 4)", 2),
        ("a place", "(0, 1, 0)", "(0, 1.5, 0)", 2),
        ("a turn", "(0, 1, 0)", "(0, 1, 0):turn('y', 30)", 2),
        ("a mirror", "(0, 1, 0)", "(0, 1, 0):mirror('z')", 2),
        ("a mirror of the part", "    })", "    }):mirror('x')", 2),
        (
            "a shape less",
            "ka.box(1, 1, 1):move(0, 3, 0):paint(wood),",
            "",
            2,
        ),
        (
            "a material",
            "(0, 3, 0):paint(wood)",
            "(0, 3, 0):paint(iron)",
            2,
        ),
        ("no material", "(0, 3, 0):paint(wood)", "(0, 3, 0)", 2),
        // Neither has a picture, so nothing but the place of the material tells them.
        ("no plain material", "(0, 5, 0):paint(iron)", "(0, 5, 0)", 2),
        ("a place along X", "(0, 5, 0)", "(0.5, 5, 0)", 2),
        ("a place along Z", "(0, 5, 0)", "(0, 5, 0.5)", 2),
        (
            "the order",
            "ka.box(1, 2, 3):move(0, 1, 0):paint(wood),
        ka.box(1, 1, 1):move(0, 3, 0):paint(wood),",
            "ka.box(1, 1, 1):move(0, 3, 0):paint(wood),
        ka.box(1, 2, 3):move(0, 1, 0):paint(wood),",
            2,
        ),
        ("the pattern", "pattern = 0.3", "pattern = 0.4", 2),
        // The mesh holds the place of its material in the model, and not what it is.
        ("the roughness", "roughness = 0.8", "roughness = 0.6", 1),
        (
            "where a pattern starts",
            "(0, 1, 0)",
            "(0, 1, 0):lay({ turn = 30 })",
            1,
        ),
        (
            "a cut",
            "(0, 1, 0)",
            "(0, 1, 0):cut({ 0, 1, 0 }, { 0, 1, 0 })",
            1,
        ),
    ];
    for (what, from, to, laid) in cases {
        let hand = Hand::new(&[]);
        hand.project.write("wood.png", &png(16, 16));
        let text = format!(
            "local wood = ka.material('wood', {{
                texture = {{ color = './wood.png' }}, pattern = 0.3, roughness = 0.8 }})
            local iron = ka.material('iron', {{ tint = '#8d9096' }})
            return ka.model({{ version = 1, make = function() return {PART} end }})"
        );
        let other = text.replacen(from, to, 1);
        assert_ne!(other, text, "{what}: {from} is not there");
        for text in [&text, &other, &text] {
            hand.project.write("main.kasset", text.as_bytes());
            hand.moves_well(&Asked::default()).unwrap();
        }
        assert_eq!(hand.remembered.laid(), laid, "{what}: {to}");
    }
}

/// One shape in many parts is made once, and laid in each of them.
#[test]
fn a_run_that_lays_too_much_is_refused_all_the_same() {
    let mut hand = Hand::new(&[(
        "main.kasset",
        "return ka.model({ version = 1,
            settings = { ka.whole('count', 1, { min = 1, max = 100 }) },
            make = function(s)
                local crate, all = ka.box(1, 1, 1), {}
                for at = 1, s.count do
                    table.insert(all, ka.part('crate', { crate }):move(2 * at, 0, 0))
                end
                return ka.part('yard', all)
            end })",
    )]);
    hand.project.limits.shapes.triangles = 100;
    for (count, is_made) in [(1.0, true), (100.0, false), (3.0, true), (100.0, false)] {
        match hand.moves_well(&with(&[("count", count)])) {
            Ok(_) => assert!(is_made, "{count} are laid"),
            Err(error) => {
                assert!(!is_made, "{count}: {error}");
                assert_eq!(error.kind, ScriptErrorKind::TooMuchMemory);
            }
        }
    }
    assert_eq!(hand.remembered.laid(), 1);
}

/// Shapes that are known take from what a run may make as if they were not.
#[test]
fn a_run_that_makes_too_much_is_refused_all_the_same() {
    let mut hand = Hand::new(&[(
        "main.kasset",
        "return ka.model({ version = 1,
            settings = { ka.whole('count', 1, { min = 1, max = 100 }) },
            make = function(s)
                local all = {}
                for at = 1, s.count do table.insert(all, ka.box(1, 1, 1):move(2 * at, 0, 0)) end
                return ka.part('yard', all)
            end })",
    )]);
    let few_triangles = Budget {
        triangles: 100,
        ..Budget::default()
    };
    let few_bytes = Budget {
        bytes: 200_000,
        ..Budget::default()
    };
    for limit in [few_triangles, few_bytes] {
        hand.project.limits.shapes = limit;
        hand.remembered = Remembered::default();
        for (count, is_made) in [(1.0, true), (100.0, false), (3.0, true), (100.0, false)] {
            let made = hand.moves_well(&with(&[("count", count)]));
            match made {
                Ok(_) => assert!(is_made, "{count} are made"),
                Err(error) => {
                    assert!(!is_made, "{count}: {error}");
                    assert_eq!(error.kind, ScriptErrorKind::TooMuchMemory);
                }
            }
        }
    }
}

#[test]
fn a_shape_that_is_refused_is_refused_again() {
    let hand = Hand::new(&[(
        "main.kasset",
        "return ka.model({ version = 1,
            settings = { ka.length('round', 0.01, { min = 0, max = 1 }) },
            make = function(s)
                return ka.part('crate', { ka.box(0.1, 0.1, 0.1, { round = s.round }) })
            end })",
    )]);
    for _ in 0..2 {
        hand.moves_well(&Asked::default()).unwrap();
        let error = hand.moves_well(&with(&[("round", 0.2)])).unwrap_err();
        assert!(error.what.contains("there is room for 0.05"), "{error}");
    }
}

const TIMED_CRATE: &str = "return ka.model({ version = 1,
    settings = { ka.length('width', 0.6, { min = 0.2, max = 2 }) },
    make = function(s)
        local wood = ka.material('wood', { tint = '#8a6a4a' })
        local floor = function() return ka.box(s.width, 0.02, 0.4, { round = 0.004 }):paint(wood) end
        local side = function() return ka.box(0.02, 0.4, 0.4, { round = 0.004 }):paint(wood) end
        local front = function() return ka.box(s.width, 0.4, 0.02, { round = 0.004 }):paint(wood) end
        local things = {
            floor(), floor():move(0, 0.4, 0),
            side():move(-s.width / 2, 0.2, 0), side():move(s.width / 2, 0.2, 0),
            front():move(0, 0.2, -0.2), front():move(0, 0.2, 0.2),
        }
        for _, x in { -0.5, 0.5 } do
            for _, z in { -0.2, 0.2 } do
                local post = ka.turned({ { 0, 0 }, { 0.02, 0 }, { 0.02, 0.4 }, { 0, 0.4 } })
                table.insert(things, post:paint(wood):move(x * s.width, 0, z))
            end
        end
        return ka.part('crate', things)
    end })";

const TIMED_LAMP: &str = "return ka.model({ version = 1, make = function()
        local steel = ka.material('steel', { tint = '#8d9096', metallic = 1 })
        return ka.part('lamp', {
            ka.turned({ { 0, 0 }, { 0.2, 0, 0.01 }, { 0.2, 0.05, 0.01 }, { 0, 0.05 } }):paint(steel),
            ka.turned({ { 0, 0 }, { 0.04, 0 }, { 0.03, 3 }, { 0, 3 } }):paint(steel),
            ka.swept({ { 0, 3, 0 }, { 0, 3.5, 0, 0.3 }, { 0.8, 3.5, 0 } }, {
                side = { 0, 0, 1 }, width = 0.04, height = 0.04, round = 0.01,
            }):paint(steel),
            ka.turned({ { 0, 0 }, { 0.2, 0, 0.01 }, { 0.05, 0.2, 0.01 }, { 0, 0.2 } }):move(0.8, 3.3, 0):paint(steel),
        })
    end })";

const TIMED_YARD: &str = "local crate = require('./crate.kasset')
local lamp = require('./lamp.kasset')
return ka.model({ version = 1,
    settings = { ka.angle('open', 0, { min = 0, max = 90 }) },
    make = function(s)
        local all = {}
        for at = 0, 399 do
            local width = if at % 2 == 0 then 0.6 else 0.8
            table.insert(all, crate:make({ width = width }):move(at % 20, 0, at // 20))
        end
        for at = 0, 59 do
            table.insert(all, lamp:make({}):move(at % 10 * 2, 0, 21 + at // 10))
        end
        local post = function() return ka.box(0.1, 2, 0.1, { round = 0.005 }) end
        table.insert(all, ka.part('posts', { post(), post():move(3, 0, 0) }))
        table.insert(all, ka.part('gate', { ka.box(2.8, 1.8, 0.05, { round = 0.005 }) }):turn('y', s.open))
        return ka.part('yard', all)
    end })";

/// Four hundred crates and sixty lamps, each placed by its own call, of which one setting turns one gate:
/// the table to put with the change. No time makes it fail.
#[test]
#[ignore = "it proves nothing, and is run when its figures are asked for"]
fn a_yard_is_timed() {
    let mut hand = Hand::new(&[
        ("main.kasset", TIMED_YARD),
        ("crate.kasset", TIMED_CRATE),
        ("lamp.kasset", TIMED_LAMP),
    ]);
    hand.project.limits.time = Duration::from_secs(60);
    let ms = |time: Duration| time.as_secs_f64() * 1e3;
    println!(
        "| gate | made | script, ms | shapes and meshes, ms | whole run, ms | shapes made | meshes laid |"
    );
    println!("|---|---|---|---|---|---|---|");
    let line = |open: f64, how: &str, whole: Duration, (made, _): Answer, count: &str| {
        let took = made.unwrap().took;
        let (script, shapes, whole) = (ms(took.script), ms(took.shapes), ms(whole));
        println!("| {open} | {how} | {script:.1} | {shapes:.1} | {whole:.1} | {count} |");
    };
    for open in [0.0, 15.0, 30.0, 45.0, 60.0] {
        let asked = with(&[("open", open)]);
        let start = Instant::now();
        let alone = hand.project.model_with("main.kasset", &asked);
        line(open, "from nothing", start.elapsed(), alone, "all | all");
        let before = (hand.remembered.made(), hand.remembered.laid());
        let start = Instant::now();
        let after = hand.moves(&asked);
        let whole = start.elapsed();
        let made = hand.remembered.made() - before.0;
        let laid = hand.remembered.laid() - before.1;
        let count = format!("{made} | {laid}");
        line(open, "with the memory", whole, after, &count);
    }
    let weight = hand.remembered.weight() as f64 / f64::from(1 << 20);
    println!("\nThe memory counts {weight:.1} MiB.");
}
