//! What a script says that its parts are made of, whatever they are painted with.

mod common;

use kassets_core::matters::{Matter, MatterFacts, NotBroken};
use kassets_core::solids::{Form, Pieces};
use kassets_script::motions::{Runs, Unnoted, note};
use kassets_script::{Asked, Made, ScriptErrorKind, Stop};

use common::{Project, assert_error, error_of};

const STOOL: &[u8] =
    include_bytes!("../../kassets-core/tests/projects/0.5.0/project/furniture/stool-low.glb");

/// A model whose `make` gives a part `yard` that holds `things`, of `concrete`. `brick` is another matter,
/// and `lamp` is only a name.
fn yard(things: &str) -> String {
    format!(
        "\
local raw = ka.material('raw', {{ tint = '#8c8379' }})
local concrete = ka.matter('concrete', {{ pieces = 0.25, inside = raw }})
local brick = ka.matter('brick', {{ id = 'red_brick', pieces = 0.1, seed = 3 }})
local lamp = ka.matter('lamp')
return ka.model({{ version = 1, make = function(s)
	return ka.part('yard', {{ {things} }}, {{ matter = concrete }})
end }})
"
    )
}

#[track_caller]
fn made(project: &Project, name: &str) -> Made {
    let made = project.model(name);
    made.unwrap_or_else(|error| panic!("{error}"))
}

#[track_caller]
fn made_of(things: &str) -> Made {
    made(
        &Project::new(&[("yard.kasset", &yard(things))]),
        "yard.kasset",
    )
}

/// The name of the matter of a part.
#[track_caller]
fn matter<'a>(made: &'a Made, path: &str) -> Option<&'a str> {
    let part = made.reading.model.part_at(path);
    let part = part.unwrap_or_else(|| panic!("no part {path}"));
    made.made_of.matter(part).map(|it| it.name.as_str())
}

#[test]
fn a_part_has_a_matter() {
    let made = made_of(
        "ka.part('wall', { ka.box(2, 1, 0.2) }, { matter = brick }),
		ka.part('post', { ka.box(0.1, 1, 0.1) }, { matter = lamp }):named('post_east'),
		ka.point('gate'), ka.volume('reach', 1, 1, 1)",
    );
    assert_eq!(matter(&made, "yard"), Some("concrete"));
    assert_eq!(matter(&made, "yard/wall"), Some("brick"));
    assert_eq!(matter(&made, "yard/post_east"), Some("lamp"));
    // Neither is broken, nor made of anything.
    assert_eq!(matter(&made, "yard/gate"), None);
    assert_eq!(matter(&made, "yard/reach"), None);
    let wanted = [
        Matter {
            name: "concrete".into(),
            id: "concrete".into(),
            pieces: Some(0.25),
            into: None,
            inside: Some("raw".into()),
            seed: Some(0),
        },
        Matter {
            name: "brick".into(),
            id: "red_brick".into(),
            pieces: Some(0.1),
            into: None,
            inside: None,
            seed: Some(3),
        },
        Matter {
            name: "lamp".into(),
            id: "lamp".into(),
            pieces: None,
            into: None,
            inside: None,
            seed: None,
        },
    ];
    assert_eq!(made.made_of.matters, wanted);
}

#[test]
fn what_a_part_holds_has_its_matter_unless_it_says_its_own() {
    let made = made_of(
        "ka.part('row', { ka.part('wall', { ka.box(2, 1, 0.2) }) }),
		ka.part('house', {
			ka.part('side', { ka.box(1, 1, 0.1) }),
			ka.part('sign', { ka.box(0.2, 0.2, 0.01) }, { matter = lamp }),
		}, { matter = brick })",
    );
    for (path, wanted) in [
        ("yard/row", "concrete"),
        ("yard/row/wall", "concrete"),
        ("yard/house", "brick"),
        ("yard/house/side", "brick"),
        ("yard/house/sign", "lamp"),
    ] {
        assert_eq!(matter(&made, path), Some(wanted), "{path}");
    }
    assert!(made.made_of.not_broken.iter().all(Option::is_none));
}

#[test]
fn a_model_that_is_placed_keeps_its_own_matter() {
    let shared = "return { slate = ka.matter('slate', { pieces = 0.1 }) }";
    let wall = "\
local shared = require('./shared')
return ka.model({ version = 1, make = function()
	return ka.part('wall', { ka.box(2, 1, 0.2), ka.part('top', { ka.box(2, 0.1, 0.3) }) }, { matter = shared.slate })
end })
";
    let boxed = "\
return ka.model({ version = 1, make = function()
	return ka.part('crate', { ka.box(1, 1, 1), ka.part('lid', { ka.box(1, 0.1, 1) }) })
end })
";
    let locals = "\
local wall, crate = require('./wall.kasset'), require('./crate.kasset')
local stool, shared = ka.file('./stool.glb'), require('./shared')
";
    let things = "\
		wall:make(), crate:make(), stool:make():named('stool'),
		ka.part('bench', { ka.box(1, 0.4, 0.4) }, { matter = shared.slate })";
    let project = Project::new(&[
        ("yard.kasset", &format!("{locals}{}", yard(things))),
        ("wall.kasset", wall),
        ("crate.kasset", boxed),
        ("shared.luau", shared),
    ]);
    project.write("stool.glb", STOOL);
    let made = made(&project, "yard.kasset");
    for (path, wanted) in [
        ("yard", Some("concrete")),
        ("yard/wall", Some("slate")),
        ("yard/wall/top", Some("slate")),
        // It says none, and what places it cannot say it.
        ("yard/crate", None),
        ("yard/crate/lid", None),
        ("yard/stool", None),
        ("yard/stool/seat", None),
        ("yard/bench", Some("slate")),
    ] {
        assert_eq!(matter(&made, path), wanted, "{path}");
    }
    // Two scripts that ask one module for a matter have one.
    assert_eq!(made.made_of.matters.len(), 2);
    // The file is said, and not the crate, whose script may say it.
    let model = &made.reading.model;
    let said = |path: &str| made.made_of.not_broken[model.part_at(path).unwrap()];
    assert_eq!(said("yard/stool"), Some(NotBroken::File));
    assert_eq!(said("yard/stool/seat"), None);
    assert_eq!(said("yard/crate"), None);
    // The bench is of slate: nothing of the yard is of concrete, and the crate is of nothing.
    assert_eq!(said("yard"), Some(NotBroken::Placed));

    let given = yard("crate:make({}, { matter = brick })");
    project.write("given.kasset", format!("{locals}{given}").as_bytes());
    let error = project.model("given.kasset").unwrap_err();
    let what = "a model that is placed has the matter that its own script says";
    assert_error(&error, ScriptErrorKind::Failed, Some(8), what);
}

#[test]
fn a_matter_is_not_a_material() {
    let wall = |paint: &str, matter: &str| {
        made_of(&format!(
            "ka.part('wall', {{ ka.box(2, 1, 0.2){paint} }}, {{ {matter} }})"
        ))
    };
    let bare = wall("", "matter = brick");
    let painted = wall(":paint(raw)", "matter = brick");
    assert_eq!(matter(&painted, "yard/wall"), matter(&bare, "yard/wall"));
    // Another matter leaves the model as it is, to the last bit: its shapes, its materials and its parts.
    let other = wall(":paint(raw)", "matter = lamp");
    let model = |made: &Made| format!("{:?}", made.reading.model);
    assert_eq!(model(&painted), model(&other));
    // The material inside is worn by nothing yet.
    assert!(bare.reading.model.materials.is_empty());

    for (writes, says) in [
        (
            "ka.part('wall', {}, { matter = ka.material('oak') })",
            "\"matter\" of ka.part is a material: a matter is asked for",
        ),
        (
            "ka.box(1, 1, 1):paint(ka.matter('oak'))",
            "the material of :paint is a matter: a material is asked for",
        ),
        (
            "ka.matter('oak', { pieces = 0.1, inside = ka.matter('pine') })",
            "\"inside\" of ka.matter is a matter: a material is asked for",
        ),
        (
            "ka.matter('oak', { piece = 0.1 })",
            "ka.matter has no option \"piece\": \"pieces\"?",
        ),
    ] {
        assert_eq!(error_of(&format!("local _ = {writes}")).what, says);
    }
    // Of one name, they are still two things.
    common::holds("return ka.material('oak') ~= nil and ka.matter('oak', { pieces = 1 }) ~= nil");
}

#[test]
fn two_matters_of_one_name_and_two_ids_are_refused() {
    let first = "local oak = ka.matter('oak', { pieces = 0.1 })\n";
    let error = error_of(&format!(
        "{first}local _ = ka.matter('oak', {{ id = 'wood', pieces = 0.1 }})"
    ));
    let says = "another matter \"oak\" at main.luau:1: \"id\" is not the same";
    assert_error(&error, ScriptErrorKind::Failed, Some(2), says);
    let error = error_of(&format!(
        "{first}local _ = ka.matter('wood', {{ id = 'oak' }})"
    ));
    let says = "has the identity \"oak\", as the matter \"oak\" at main.luau:1 has";
    assert_error(&error, ScriptErrorKind::Failed, Some(2), says);
}

#[test]
fn one_matter_breaks_in_several_ways() {
    let made = made_of(
        "ka.part('large', { ka.box(2, 1, 0.2) }, { matter = ka.matter('brick', { id = 'red_brick', pieces = 0.5 }) }),
		ka.part('other', { ka.box(2, 1, 0.2) }, { matter = ka.matter('brick', { id = 'red_brick', pieces = 0.1, seed = 4 }) }),
		ka.part('raw', { ka.box(2, 1, 0.2) }, { matter = ka.matter('brick', { id = 'red_brick', pieces = 0.1, seed = 3, inside = raw }) }),
		ka.part('whole', { ka.box(2, 1, 0.2) }, { matter = ka.matter('brick', { id = 'red_brick' }) }),
		ka.part('plain', { ka.box(2, 1, 0.2) }, { matter = brick }),
		ka.part('again', { ka.box(2, 1, 0.2) }, { matter = ka.matter('brick', { id = 'red_brick', pieces = 0.1, seed = 3 }) })",
    );
    let model = &made.reading.model;
    let of = |name: &str| {
        let part = model.part_at(&format!("yard/{name}")).unwrap();
        made.made_of.matter(part).unwrap()
    };
    for (name, pieces, inside, seed) in [
        ("large", Some(0.5), None, Some(0)),
        ("other", Some(0.1), None, Some(4)),
        ("raw", Some(0.1), Some("raw"), Some(3)),
        ("whole", None, None, None),
        ("plain", Some(0.1), None, Some(3)),
        ("again", Some(0.1), None, Some(3)),
    ] {
        let own = of(name);
        assert_eq!((&*own.name, &*own.id), ("brick", "red_brick"), "{name}");
        let found = (own.pieces, own.inside.as_deref(), own.seed);
        assert_eq!(found, (pieces, inside, seed), "{name}");
    }
    // Two calls that say the same are one: that of the yard, and the five of the brick.
    assert_eq!(made.made_of.matters.len(), 6);
    let facts = MatterFacts::of(made.made_of.matters.iter());
    let said: Vec<_> = facts.iter().map(|it| (&*it.id, it.breaks.len())).collect();
    assert_eq!(said, [("concrete", 1), ("red_brick", 4)]);
}

#[test]
fn a_movement_does_not_change_a_matter() {
    let gate = "\
local oak, iron = ka.matter('oak'), ka.matter('iron')
return ka.model({
	version = 1,
	settings = { ka.angle('open', 0, { min = 0, max = 90 }) },
	motions = { ka.motion('open', 'open', 0, 90, { seconds = 1 }) },
	make = function(s)
		local leaf = ka.part('leaf', { ka.box(1, 1, 0.1) }, { matter = if s.open > 45 then iron else oak })
		return ka.part('gate', { leaf:turn('y', s.open) })
	end,
})
";
    let noted = |script: &str| {
        let project = Project::new(&[("gate.kasset", script)]);
        let rest = made(&project, "gate.kasset");
        let run = |asked: &Asked| project.model_with("gate.kasset", asked).0;
        note(
            &rest.motions[0],
            &rest,
            &Asked::default(),
            &Stop::default(),
            &mut Runs::new(1),
            run,
        )
    };
    match noted(gate) {
        Err(Unnoted::Refused(what)) => {
            assert!(what.contains("changes the matter of gate/leaf"), "{what}");
        }
        other => panic!("it is not refused: {other:?}"),
    }
    assert!(noted(&gate.replace("then iron", "then oak")).is_ok());
}

#[test]
fn one_open_shape_keeps_a_part_whole() {
    let made = made_of(
        "ka.part('two', { ka.box(1, 1, 1), ka.box(1, 1, 1):move(2, 0, 0) }),
		ka.part('tray', { ka.box(1, 1, 1), ka.skin({ ka.ring(1, 1, 0.5), ka.ring(1, 1, 0.8) }, { open = 'end' }) }),
		ka.part('bowl', { ka.skin({ ka.ring(0.4, 0.4, 0), ka.ring(0.6, 0.6, 0.3) }, { open = 'end' }) }),
		ka.part('cut', { ka.box(1, 1, 1):cut({ 0, 0, 0 }, { 0, 1, 0 }) }),
		ka.part('signed', { ka.box(1, 1, 1):sign(raw, { 0, 0, 0.5 }, { 0, 0, 1 }, 0.4, { height = 0.2 }) }),
		ka.part('named', { ka.box(1, 1, 1), ka.box(1, 1, 1):move(2, 0, 0) }, { matter = lamp })",
    );
    let model = &made.reading.model;
    for (path, wanted) in [
        ("yard", None),
        ("yard/two", None),
        ("yard/tray", Some(NotBroken::OneOpen(2))),
        ("yard/bowl", Some(NotBroken::Open)),
        ("yard/cut", None),
        ("yard/signed", None),
        // Nothing asks for its pieces.
        ("yard/named", None),
    ] {
        let part = model.part_at(path).unwrap();
        assert_eq!(made.made_of.not_broken[part], wanted, "{path}");
    }
    let why = NotBroken::OneOpen(4).to_string();
    let wanted = "one of its 4 shapes is open, and has no inside. Close it, as ka.skin does without \"open\", or \
                  give it its own part";
    assert_eq!(why, wanted);
}

/// Why each of these parts of a yard of concrete is not broken. The yard places a crate that says no matter.
#[track_caller]
fn not_broken(things: &str, wanted: &[(&str, Option<NotBroken>)]) {
    let crate_script = "\
return ka.model({ version = 1, make = function()
	return ka.part('crate', { ka.box(1, 1, 1) })
end })
";
    let locals = "local crate = require('./crate.kasset')\n";
    let project = Project::new(&[
        ("yard.kasset", &format!("{locals}{}", yard(things))),
        ("crate.kasset", crate_script),
    ]);
    let made = made(&project, "yard.kasset");
    for (path, wanted) in wanted {
        let part = made.reading.model.part_at(path).unwrap();
        assert_eq!(made.made_of.not_broken[part], *wanted, "{path}: {things}");
    }
}

#[test]
fn a_matter_on_placed_models_alone_breaks_nothing() {
    let placed = Some(NotBroken::Placed);
    not_broken("crate:make()", &[("yard", placed), ("yard/crate", None)]);
    // It goes down to the parts of the yard, and none of them has a shape.
    let row = "ka.part('row', { crate:make() })";
    not_broken(row, &[("yard", placed), ("yard/row", None)]);
    let of_another = "crate:make(), ka.part('post', { ka.box(0.1, 1, 0.1) }, { matter = lamp })";
    not_broken(of_another, &[("yard", placed), ("yard/post", None)]);
    // A shape of its own, in it or in a part that it holds, is broken.
    not_broken("crate:make(), ka.box(1, 1, 1)", &[("yard", None)]);
    let beside = "crate:make(), ka.part('row', { ka.part('wall', { ka.box(1, 1, 1) }) })";
    not_broken(beside, &[("yard", None)]);
    // One that holds nothing asks for nothing.
    not_broken("ka.point('gate')", &[("yard", None)]);
}

#[test]
fn pieces_as_large_as_a_part_leave_it_whole() {
    let large = "{ matter = ka.matter('large', { pieces = 3 }) }";
    let legs = "ka.extruded({ { 0, 0, 0 }, { 1, 0, 0 }, { 1, 0, 1 }, { 0.8, 0, 1 }, { 0.8, 0, 0.2 }, \
                { 0.2, 0, 0.2 }, { 0.2, 0, 1 }, { 0, 0, 1 } }, 0.2)";
    let whole = Some(NotBroken::Whole(3.0));
    for (shape, wanted) in [
        ("ka.box(2, 1, 0.2)".to_owned(), whole),
        // Two squares.
        ("ka.box(5, 1, 0.2)".to_owned(), None),
        (legs.to_owned(), whole),
        // What is left of it is its two legs: a piece each.
        (format!("{legs}:cut({{ 0, 0, 0.5 }}, {{ 0, 0, -1 }})"), None),
        // Two shapes are a piece each.
        ("ka.box(2, 1, 0.2), ka.box(1, 1, 1)".to_owned(), None),
    ] {
        let part = format!("ka.part('it', {{ {shape} }}, {large})");
        not_broken(&part, &[("yard/it", wanted)]);
    }
}

/// A plate goes with its bolts, which are too small to come off alone.
#[test]
fn a_plate_and_its_bolts_stay_in_one() {
    let large = "{ matter = ka.matter('large', { pieces = 3 }) }";
    let plate = "ka.box(2, 0.1, 2)";
    let bolts = |height: f64| -> String {
        let bolt = |at: i32| format!(", ka.box(0.1, 0.3, 0.1):move({at} / 5, {height}, 0)");
        (-4..5).map(bolt).collect()
    };
    let tied = Some(NotBroken::Tied(Pieces::from(3.0)));
    // Away from the plate, each of them is a piece.
    for (height, wanted) in [(0.0, tied), (1.0, None)] {
        let shapes = format!("{plate}{}", bolts(height));
        let part = format!("ka.part('it', {{ {shapes} }}, {large})");
        not_broken(&part, &[("yard/it", wanted)]);
    }
}

#[test]
fn a_matter_says_what_it_breaks_into() {
    let made = made_of(
        "ka.part('lumps', { ka.box(2, 0.2, 0.03) }, { matter = ka.matter('oak', { pieces = 0.05 }) }),
		ka.part('wood', { ka.box(2, 0.2, 0.03) }, { matter = ka.matter('oak', { pieces = 0.05, into = 'splinters' }) }),
		ka.part('again', { ka.box(2, 0.2, 0.03) }, { matter = ka.matter('oak', { pieces = 0.05, into = 'splinters' }) })",
    );
    let into = |name: &str| {
        let part = made.reading.model.part_at(&format!("yard/{name}"));
        made.made_of.matter(part.unwrap()).unwrap().into
    };
    assert_eq!(into("lumps"), None);
    assert_eq!(into("wood"), Some(Form::Splinters));
    assert_eq!(into("again"), Some(Form::Splinters));
    // One matter for the game, broken in two ways that differ by this word alone.
    let facts = MatterFacts::of(made.made_of.matters.iter());
    let [_, oak] = &facts[..] else {
        panic!("{facts:?}");
    };
    let ways: Vec<_> = oak.breaks.iter().map(|it| (it.pieces, it.into)).collect();
    assert_eq!(ways, [(0.05, None), (0.05, Some(Form::Splinters))]);

    for (options, says) in [
        (
            "pieces = 0.05, into = 'splinter'",
            "\"into\" of ka.matter is \"splinter\": \"splinters\"?",
        ),
        (
            "pieces = 0.05, into = 'lumps'",
            "\"into\" of ka.matter is \"lumps\": leave it out, and the pieces are lumps",
        ),
        (
            "pieces = 0.05, into = 'shards'",
            "\"into\" of ka.matter is \"shards\": there are \"splinters\"",
        ),
        (
            "pieces = 0.05, into = 8",
            "\"into\" of ka.matter is a number: a word is asked for",
        ),
        (
            "into = 'splinters'",
            "the matter \"oak\" has \"into\" and no \"pieces\": it is broken only once their size is said",
        ),
    ] {
        let error = error_of(&format!("local _ = ka.matter('oak', {{ {options} }})"));
        assert_eq!(error.what, says);
    }
}

#[test]
fn splinters_as_large_as_a_part_leave_it_whole() {
    let wood = "{ matter = ka.matter('oak', { pieces = 0.2, into = 'splinters' }) }";
    let whole = Some(NotBroken::Splinters(0.2));
    for (shape, wanted) in [
        ("ka.box(2, 0.2, 0.03)", whole),
        ("ka.box(2, 0.2, 0.03):turn('z', 37)", whole),
        // The smallest splinters break the first two, and leave the third one whole too.
        ("ka.box(0.11, 0.02, 0.02)", whole),
        ("ka.box(2, 0.018, 0.018)", whole),
        ("ka.box(0.11, 0.012, 0.012)", Some(NotBroken::Thin(0.2))),
        // Two across, then two along.
        ("ka.box(2, 0.4, 0.03)", None),
        ("ka.box(2.5, 0.2, 0.03)", None),
    ] {
        let part = format!("ka.part('it', {{ {shape} }}, {wood})");
        not_broken(&part, &[("yard/it", wanted)]);
    }
}
