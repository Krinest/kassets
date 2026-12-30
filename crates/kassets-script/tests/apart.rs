//! `ka.part(name, list, { apart })`: how far the pieces that a part draws may be from the nearest one.

mod common;

use common::{Project, holding, made};

const LIMITS: &str = "from 0.00001 to 1000000 metres";

#[test]
fn a_part_says_how_far_its_pieces_may_be() {
    let made = made(
        "\
return ka.part('car', {
	ka.part('body', { ka.box(1, 0.3, 1) }),
	ka.part('wheel', { ka.part('rim', { ka.box(0.1, 0.4, 0.4):move(0.57, 0, 0) }) }, { apart = 0.03 }),
})",
    );
    let made = made.unwrap();
    // The rim that the wheel holds does not say it: it follows what holds it.
    assert_eq!(made.made_of.apart, [None, None, Some(0.03), None]);
}

#[test]
fn what_is_said_follows_the_copies_of_a_part() {
    let made = made(
        "\
local wheel = ka.part('wheel', { ka.box(0.1, 0.4, 0.4) }, { apart = 0.03 })
return ka.part('car', {
	wheel:move(1, 0, 0),
	wheel:named('spare', { label = 'In the boot' }):move(-1, 0, 0),
	wheel:turn('z', 90):mirror('x'),
	ka.part('plain', { ka.box(0.1, 0.1, 0.1) }),
})",
    );
    let made = made.unwrap();
    let apart = [None, Some(0.03), Some(0.03), Some(0.03), None];
    assert_eq!(made.made_of.apart, apart);
}

#[test]
fn a_part_that_another_script_gives_brings_its_own() {
    let wheel = "\
return ka.model({ version = 1, make = function()
	return ka.part('wheel', { ka.box(0.1, 0.4, 0.4) }, { apart = 0.03 })
end })";
    let car = "\
local wheel = require('./wheel.kasset')
return ka.model({ version = 1, make = function()
	return ka.part('car', { ka.part('body', { ka.box(1, 0.3, 1) }), wheel:make({}):move(0.6, 0, 0) })
end })";
    let project = Project::new(&[("car.kasset", car), ("wheel.kasset", wheel)]);
    let made = project.model("car.kasset").unwrap();
    assert_eq!(made.made_of.apart, [None, None, Some(0.03)]);
}

#[test]
fn a_part_that_says_nothing_says_nothing() {
    let made = holding("ka.part('wheel', { ka.box(1, 1, 1) }), ka.point('lamp')").unwrap();
    assert_eq!(made.made_of.apart, [None, None, None]);
}

#[test]
fn a_length_that_is_no_length_is_refused_as_the_others_are() {
    let refused = [
        ("0", "0"),
        ("-0.01", "-0.01"),
        ("0/0", "not a number"),
        ("math.huge", "infinite"),
        ("-math.huge", "infinite"),
        ("2e6", "2000000"),
    ];
    for (written, said) in refused {
        let part = format!("ka.part('wheel', {{ ka.box(1, 1, 1) }}, {{ apart = {written} }})");
        let what = holding(&part).unwrap_err().what;
        assert_eq!(
            what,
            format!("\"apart\" of ka.part is {said}: {LIMITS}"),
            "{written}"
        );
    }
    let part = "ka.part('wheel', { ka.box(1, 1, 1) }, { apart = '3 cm' })";
    let what = holding(part).unwrap_err().what;
    assert_eq!(
        what,
        "\"apart\" of ka.part is a text: a number is asked for"
    );
}
