//! The places of a text put on a model that is made, beside what a run gives with that text.

mod common;

use std::collections::BTreeMap;

use kassets_core::Model;
use kassets_core::by_hand::read;
use kassets_core::by_hand::repeating::{Assembly, repeated};
use kassets_core::by_hand::standing::{NotPut, Placer, Puts};
use kassets_core::by_hand::writing::{Gesture, to_millimetre, written, written_all};
use kassets_core::changes::{Choices, Given, PieceTried};
use kassets_core::report::FindingKind;
use kassets_script::{Asked, Instead, Made};

use common::Project;

/// Its root is not where it was drawn, and a part of it is turned: what it holds is counted from there.
const CRATE: &str = "\
return ka.model({
	version = 1,
	settings = { ka.length('high', 1, { min = 0.3, max = 2 }) },
	make = function(s)
		return ka.part('crate', {
			ka.box(1, s.high, 0.7),
			ka.part('lid', {
				ka.box(1.1, 0.1, 0.8),
				ka.part('handle', { ka.box(0.3, 0.04, 0.05):move(0.1, 0, 0) }):turn('y', 11):move(0.1, 0.07, 0.3),
			}):turn('z', 13):move(0.013, s.high / 1.7, 0.1),
		}):move(0, s.high / 3, 0.017)
	end,
})
";

/// Pieces of a loop, some of them in a group that is turned, and in one that is a mirror too.
const YARD: &str = "\
local crate = require('./crate.kasset')
return ka.model({
	version = 1,
	placed = './yard.placed.toml',
	make = function()
		local function row(name)
			local things = {}
			for i = 1, 3 do
				table.insert(things, crate:make():turn('y', 7 * i):move(1.3 * i, 0, i / 7):named('crate_' .. i))
			end
			return ka.part(name, things)
		end
		return ka.part('yard', {
			ka.part('slab', { ka.box(8, 0.1, 8) }),
			crate:make():turn('x', 90):move(0.1, 0.2, 0.3),
			crate:make():mirror('z'):move(1 / 3, 0, -2):named('mirrored'),
			row('row'):turn('y', 37):move(-1.1, 0, 0.7),
			row('back'):mirror('x'):turn('y', -23):move(0.7, 0.1, 1 / 9),
		})
	end,
})
";

const NOTHING: &str = "version = 1\n";

const MOVED: &str = "\
version = 1

[[placed]]
key = 'yard/crate'
at = [0.4, 0.05, -1.234]
turn = 33.3

[[placed]]
key = 'yard/mirrored'
turn = 15

[[placed]]
key = 'yard/row/crate_2'
at = [1.7, 0.123, 0.456]
turn = -72.5

[[placed]]
key = 'yard/back/crate_1'
at = [0.777, 0, 2.1]
turn = 5

[[placed]]
key = 'yard/back/crate_3'
at = [3.3, 0.001, 0.1]
";

const ADDED: &str = "\
version = 1

[[placed]]
key = 'yard/row/crate_2'
at = [1.9, 0, 0.4]

[[placed]]
key = 'yard/back/crate_k7m2'
model = './crate.kasset'
at = [-0.3, 0.8, 0]
turn = 12.5
settings = { high = 0.5 }
";

fn project() -> Project {
    Project::new(&[
        ("yard.kasset", YARD),
        ("crate.kasset", CRATE),
        ("yard.placed.toml", NOTHING),
    ])
}

/// What a run gives with this text.
#[track_caller]
fn run(project: &Project, text: &str, asked: &Asked) -> Made {
    project.write("yard.placed.toml", text.as_bytes());
    let (made, _) = project.model_with("yard.kasset", asked);
    made.unwrap_or_else(|error| panic!("{error}"))
}

/// What this text changes in a model that was made with another.
fn put(made: &Made, text: &str) -> Result<Puts, NotPut> {
    let pieces = read(text).unwrap().pieces;
    Placer::new(&made.reading.model, made.stands.clone()).put(&pieces)
}

/// The path of each part, and its two places to the last bit.
fn places(model: &Model) -> Vec<(String, [[u32; 16]; 2])> {
    let parts = model.parts.iter().enumerate();
    let places = parts.map(|(at, part)| {
        let bits = [part.local, part.world].map(|it| it.to_cols_array().map(f32::to_bits));
        (model.part_path(at), bits)
    });
    places.collect()
}

#[test]
fn a_piece_moved_without_a_run_is_where_the_script_puts_it() {
    let project = project();
    let asked = Asked::default();
    let elsewhere = ADDED.replace("[-0.3, 0.8, 0]", "[1.1, 0.2, 0.35]");
    let elsewhere = elsewhere.replace("turn = 12.5", "turn = 90");
    let turned = MOVED.replace("turn = 33.3", "turn = 33.4");
    for (from, to) in [
        (NOTHING, MOVED),
        (MOVED, NOTHING),
        (MOVED, &*turned),
        (ADDED, &*elsewhere),
    ] {
        let made = run(&project, from, &asked);
        let truth = run(&project, to, &asked).reading.model;
        let mut puts = put(&made, to).unwrap();
        assert!(puts.gone.is_empty());
        let mut model = made.reading.model;
        let before = places(&model);
        assert_ne!(before, places(&truth));
        puts.swap(&mut model);
        assert_eq!(places(&model), places(&truth));
        // Nothing else of the model is of its places.
        assert!(model == truth);
        // Given up, it is as it was.
        puts.swap(&mut model);
        assert_eq!(places(&model), before);
    }
}

#[test]
fn only_what_is_moved_is_put() {
    let project = project();
    let made = run(&project, MOVED, &Asked::default());
    assert_eq!(put(&made, MOVED), Ok(Puts::default()));
    // The piece, its lid and its handle.
    let puts = put(&made, &MOVED.replace("turn = 15", "turn = 16")).unwrap();
    let model = &made.reading.model;
    let moved = puts.moved.iter().map(|it| model.part_path(it.part));
    let moved: Vec<String> = moved.collect();
    let expected = [
        "yard/mirrored",
        "yard/mirrored/lid",
        "yard/mirrored/lid/handle",
    ];
    assert_eq!(moved, expected);
    // What is drawn, what is in another model and what is not there stay, as in a run.
    let other = "\
[[placed]]
key = 'yard/slab'
at = [1, 0, 0]

[[placed]]
key = 'yard/crate/lid'
turn = 5

[[placed]]
key = 'yard/crate_9'
gone = true
";
    let made = run(&project, NOTHING, &Asked::default());
    assert_eq!(put(&made, other), Ok(Puts::default()));
}

#[test]
fn a_piece_taken_away_without_a_run_leaves_the_others_where_they_are() {
    let project = project();
    let asked = Asked::default();
    let away = "[[placed]]\nkey = 'yard/row/crate_2'\ngone = true\n";
    let made = run(&project, ADDED, &asked);
    // One of the script, and the one that a hand put down.
    let puts = put(&made, away).unwrap();
    assert_eq!((puts.moved.len(), puts.gone.len()), (0, 6));
    let all = places(&made.reading.model).into_iter().enumerate();
    let left = all.filter(|(at, _)| !puts.gone.contains(at));
    let left: Vec<_> = left.map(|(_, place)| place).collect();
    let taken = run(&project, away, &asked);
    assert_eq!(left, places(&taken.reading.model));
    // It is not in that model: only a run brings it back.
    assert_eq!(put(&taken, NOTHING), Err(NotPut::Runs));
}

#[test]
fn what_is_more_than_a_place_asks_for_a_run() {
    let project = project();
    let asked = Asked::default();
    let made = run(&project, NOTHING, &asked);
    assert_eq!(put(&made, ADDED), Err(NotPut::Runs));
    let made = run(&project, ADDED, &asked);
    let higher = ADDED.replace("high = 0.5", "high = 0.6");
    assert_eq!(put(&made, &higher), Err(NotPut::Runs));
}

#[test]
fn a_piece_that_keeps_its_settings_goes_where_a_run_puts_it() {
    let project = project();
    let asked = Asked::default();
    let kept = "[[placed]]\nkey = 'yard/crate'\nsettings = { high = 0.4 }\n";
    // Only a run makes it again, one way and the other.
    let plain = run(&project, NOTHING, &asked);
    assert_eq!(put(&plain, kept), Err(NotPut::Runs));
    let made = run(&project, kept, &asked);
    assert_eq!(put(&made, NOTHING), Err(NotPut::Runs));
    let higher = kept.replace("0.4", "0.5");
    assert_eq!(put(&made, &higher), Err(NotPut::Runs));
    // It is moved without one, and taken away.
    let moved = format!("{kept}at = [0.4, 0.05, -1.234]\nturn = 33.3\n");
    let truth = run(&project, &moved, &asked).reading.model;
    let mut model = made.reading.model.clone();
    put(&made, &moved).unwrap().swap(&mut model);
    assert_eq!(places(&model), places(&truth));
    let away = "[[placed]]\nkey = 'yard/crate'\ngone = true\n";
    assert_eq!(put(&made, away).unwrap().gone.len(), 3);
}

/// Keeps a height that is tried on a piece. It is then where it was seen, and its script did not move it.
#[track_caller]
fn keeps_where_it_is_seen(project: &Project, text: &str, key: &str) {
    let mut with = PieceTried::default();
    with.settings
        .put("high", Some(Given::Number(0.5)), &["high"]);
    let tried = Asked {
        placed: BTreeMap::from([(key.to_owned(), Instead::from(&with))]),
        ..Asked::default()
    };
    let seen = run(project, text, &tried);
    let placer = Placer::new(&seen.reading.model, seen.stands.clone());
    let stays = placer.stays(key, &read(text).unwrap().pieces);
    let was = placer.given_with(key);
    let gestures = [Some(Gesture::Keeps { with, was }), stays];
    let gestures = gestures.into_iter().flatten();
    let gestures: Vec<(String, Gesture)> = gestures.map(|it| (key.to_owned(), it)).collect();
    let kept = written_all(text, &gestures).unwrap();
    let made = run(project, &kept, &Asked::default());
    let world = |made: &Made| {
        let model = &made.reading.model;
        model.parts[model.part_at(key).unwrap()].world
    };
    let (now, before) = (world(&made), world(&seen));
    // A place is written to the millimetre.
    assert!(
        now.abs_diff_eq(before, 1e-3),
        "{kept}: {now}, and not {before}"
    );
    let mut findings = made.reading.findings.iter();
    let moved = findings.find(|it| it.kind == FindingKind::MovedSince);
    assert!(moved.is_none(), "{kept}: {moved:?}");
}

#[test]
fn a_piece_stays_where_it_is_seen_once_what_is_tried_is_kept() {
    let project = project();
    // Its height moves its root, up and sideways.
    let crate_ = CRATE.replace(
        "move(0, s.high / 3, 0.017)",
        "move(s.high / 4, s.high / 3, 0.017)",
    );
    assert_ne!(crate_, CRATE);
    project.write("crate.kasset", crate_.as_bytes());
    let at = "at = [0.4, 0.05, -1.234]\n";
    for (key, says) in [
        ("yard/crate", at.to_owned()),
        ("yard/crate", format!("{at}turn = 33.3\n")),
        // Without a place, it is turned around another one.
        ("yard/row/crate_2", "turn = 40\n".to_owned()),
        ("yard/back/crate_1", format!("{at}turn = -72.5\n")),
        (
            "yard/back/crate_k7m2",
            format!("model = './crate.kasset'\n{at}turn = 12.5\n"),
        ),
        // Where the script puts it, it goes with its settings.
        ("yard/crate", "settings = { high = 0.4 }\n".to_owned()),
    ] {
        let text = format!("version = 1\n\n[[placed]]\nkey = '{key}'\n{says}");
        keeps_where_it_is_seen(&project, &text, key);
    }

    // It had other settings as it was moved: where it was then is no place of its script any more.
    let text = "version = 1\n\n[[placed]]\nkey = 'yard/crate'\nsettings = { high = 0.4 }\n";
    let given = run(&project, text, &Asked::default()).placed[0].given;
    let was = to_millimetre(given.unwrap());
    let text = format!("{text}{at}was = {was:?}\n");
    keeps_where_it_is_seen(&project, &text, "yard/crate");
    // So was one that nobody moved.
    let text = text.replace(at, "");
    keeps_where_it_is_seen(&project, &text, "yard/crate");

    // One that is only turned stays by itself as its root goes up, and the same is so of it.
    project.write("crate.kasset", CRATE.as_bytes());
    let text = "version = 1\n\n[[placed]]\nkey = 'yard/row/crate_2'\nsettings = { high = 0.4 }\n";
    let given = run(&project, text, &Asked::default()).placed[0].given;
    let was = to_millimetre(given.unwrap());
    let text = format!("{text}turn = 15\nwas = {was:?}\n");
    keeps_where_it_is_seen(&project, &text, "yard/row/crate_2");
}

#[test]
fn a_piece_that_is_tried_goes_where_a_run_puts_it() {
    let project = project();
    let mut kept = Choices::default();
    kept.put("high", Some(Given::Number(0.4)), &["high"]);
    let tried = Instead {
        kept,
        ..Instead::default()
    };
    let asked = Asked {
        placed: BTreeMap::from([("yard/back/crate_1".to_owned(), tried)]),
        ..Asked::default()
    };
    let made = run(&project, NOTHING, &asked);
    let truth = run(&project, MOVED, &asked).reading.model;
    let mut model = made.reading.model.clone();
    put(&made, MOVED).unwrap().swap(&mut model);
    assert_eq!(places(&model), places(&truth));
}

/// Its root is turned in its own script, which is no turn of the piece.
const LAMP: &str = "\
return ka.model({
	version = 1,
	settings = { ka.length('high', 1, { min = 0.3, max = 2 }) },
	make = function(s)
		return ka.part('lamp', { ka.box(0.2, s.high, 0.4) }):turn('x', 90):turn('y', 30):move(0, 0.2, 0)
	end,
})
";

const STREET: &str = "\
local lamp = require('./lamp.kasset')
local stays = ka.model({
	version = 1,
	make = function() return ka.part('kerb', { ka.box(1, 0.1, 0.1) }) end,
})
return ka.model({
	version = 1,
	placed = './yard.placed.toml',
	make = function()
		return ka.part('street', {
			lamp:make({ high = 0.5 }):turn('y', 20):move(1, 0, 0),
			lamp:make():turn('z', 90):named('fallen'),
			stays:make(),
		})
	end,
})
";

#[test]
fn a_piece_that_is_repeated_is_the_same_one_farther() {
    let project = Project::new(&[
        ("yard.kasset", STREET),
        ("lamp.kasset", LAMP),
        ("yard.placed.toml", NOTHING),
    ]);
    let made = run(&project, NOTHING, &Asked::default());
    let model = &made.reading.model;
    let placer = Placer::new(model, made.stands.clone());
    let folder = project.folder();
    let assembly = Assembly {
        model,
        made_of: &made.made_of,
        placer: &placer,
        text: NOTHING,
        from: folder.root(),
    };
    let repeat = |key: &str| repeated(&assembly, key, 2, [0.0, 0.0, 1.5]);
    let more = repeat("street/lamp").unwrap();
    let write = |text: String, (key, gesture): &(String, _)| written(&text, key, gesture).unwrap();
    let text = more.iter().fold(NOTHING.to_owned(), write);

    let now = run(&project, &text, &Asked::default()).reading.model;
    let lamp = now.part_at("street/lamp").unwrap();
    for (rank, (key, _)) in (1..).zip(&more) {
        let other = &now.parts[now.part_at(key).expect("one more")];
        assert_eq!(other.mesh, now.parts[lamp].mesh, "{key}");
        let mut expected = now.parts[lamp].world;
        expected.w_axis.z += 1.5 * rank as f32;
        assert!(other.world.abs_diff_eq(expected, 1e-5), "{key}: {text}");
    }

    let why = repeat("street/fallen").unwrap_err();
    assert!(why.starts_with("fallen is laid down"), "{why}");
    let why = repeat("street/kerb").unwrap_err();
    assert!(why.starts_with("the model of kerb stays in"), "{why}");
}
