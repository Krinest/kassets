//! What a script says that its parts are made of, whatever they are painted with.

mod common;

use kassets_core::matters::{Matter, NotBroken};
use kassets_script::motions::{Unnoted, note};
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
            inside: Some("raw".into()),
            seed: Some(0),
        },
        Matter {
            name: "brick".into(),
            id: "red_brick".into(),
            pieces: Some(0.1),
            inside: None,
            seed: Some(3),
        },
        Matter {
            name: "lamp".into(),
            id: "lamp".into(),
            pieces: None,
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
fn two_matters_of_one_name_that_are_not_the_same_are_refused() {
    let first = "local oak = ka.matter('oak', { pieces = 0.1 })\n";
    for (second, says) in [
        ("ka.matter('oak')", "\"pieces\" is not the same"),
        (
            "ka.matter('oak', { pieces = 0.2 })",
            "\"pieces\" is not the same",
        ),
        (
            "ka.matter('oak', { pieces = 0.1, seed = 1 })",
            "\"seed\" is not the same",
        ),
        (
            "ka.matter('oak', { pieces = 0.1, inside = ka.material('raw') })",
            "\"inside\" is not the same",
        ),
        (
            "ka.matter('oak', { id = 'wood', pieces = 0.1 })",
            "\"id\" is not the same",
        ),
    ] {
        let error = error_of(&format!("{first}local _ = {second}"));
        assert_error(&error, ScriptErrorKind::Failed, Some(2), says);
        assert!(error.what.contains("at main.luau:1"), "{error:?}");
    }
    let error = error_of(&format!(
        "{first}local _ = ka.matter('wood', {{ id = 'oak' }})"
    ));
    let says = "has the identity \"oak\", as the matter \"oak\" at main.luau:1 has";
    assert_error(&error, ScriptErrorKind::Failed, Some(2), says);
    // One that says the same is the same, and 0 is the seed of one that says none.
    common::holds(&format!(
        "{first}return ka.matter('oak', {{ pieces = 0.1, seed = 0 }}) ~= nil"
    ));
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
fn a_part_that_is_broken_is_one_closed_shape() {
    let made = made_of(
        "ka.part('two', { ka.box(1, 1, 1), ka.box(1, 1, 1):move(2, 0, 0) }),
		ka.part('bowl', { ka.skin({ ka.ring(0.4, 0.4, 0), ka.ring(0.6, 0.6, 0.3) }, { open = 'end' }) }),
		ka.part('cut', { ka.box(1, 1, 1):cut({ 0, 0, 0 }, { 0, 1, 0 }) }),
		ka.part('signed', { ka.box(1, 1, 1):sign(raw, { 0, 0, 0.5 }, { 0, 0, 1 }, 0.4, { height = 0.2 }) }),
		ka.part('named', { ka.box(1, 1, 1), ka.box(1, 1, 1):move(2, 0, 0) }, { matter = lamp })",
    );
    let model = &made.reading.model;
    for (path, wanted) in [
        ("yard", None),
        ("yard/two", Some(NotBroken::Shapes(2))),
        ("yard/bowl", Some(NotBroken::Open)),
        ("yard/cut", None),
        ("yard/signed", None),
        // Nothing asks for its pieces.
        ("yard/named", None),
    ] {
        let part = model.part_at(path).unwrap();
        assert_eq!(made.made_of.not_broken[part], wanted, "{path}");
    }
}
