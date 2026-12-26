//! A variant that a script places.

mod common;

use kassets_core::Model;
use kassets_core::changes::{Changes, Look, Looks, Places, Said, Settings, Share, Target, Tint};
use kassets_script::{Made, ScriptErrorKind};

use common::{Project, assert_error};

const RED: Tint = Tint([170, 0, 0]);
const BLUE: Tint = Tint([0, 0, 170]);

/// A chair of a seat and a frame, whose materials say a colour.
const CHAIR: &str = "\
local cloth = ka.material('Fabric', { tint = '#777777', roughness = 0.9 })
local metal = ka.material('Metal', { tint = '#8d9196', metallic = 1 })
return ka.model({
	version = 1,
	settings = {
		ka.length('width', 0.5, { min = 0.4, max = 0.8 }),
		ka.length('height', 0.45, { min = 0.4, max = 0.6 }),
	},
	make = function(s)
		return ka.part('chair', {
			ka.part('seat', { ka.box(s.width, 0.05, 0.5):move(0, s.height, 0):paint(cloth) }),
			ka.part('frame', { ka.box(0.05, s.height, 0.05):paint(metal) }),
		})
	end,
})
";

/// Red, wider, and without its frame.
const MEETING_ROOM: &str = "\
version = 1
name = \"Meeting room\"
model = \"chair.luau\"

[settings]
width = 0.7
height = 0.5

[[change]]
on = { object = \"chair/seat\" }
tint = \"#aa0000\"

[[change]]
on = { material = \"Metal\" }
roughness = 0.2

[[change]]
on = { object = \"chair/frame\" }
hidden = true
";

const FILE: &str = "kassets/variants/meeting-room-4k2p.toml";

/// A room that holds what is written, beside the chair and its variant.
fn room(things: &str) -> Project {
    let room = format!(
        "local chair = require('./chair')
return ka.model({{ version = 1, make = function()
	return ka.part('room', {{ {things} }})
end }})"
    );
    Project::new(&[
        ("room.luau", &room),
        ("chair.luau", CHAIR),
        (FILE, MEETING_ROOM),
    ])
}

fn made(project: &Project) -> Made {
    let made = project.model("room.luau");
    made.unwrap_or_else(|error| panic!("{error}"))
}

/// What the only material of a part looks like.
#[track_caller]
fn look(model: &Model, looks: &Looks, path: &str) -> Look {
    let part = model.part_at(path).unwrap_or_else(|| panic!("no {path}"));
    let mut pieces = Places::of(model).pieces().collect::<Vec<_>>();
    pieces.retain(|piece| piece.part == part);
    assert_eq!(pieces.len(), 1, "{path}");
    looks.of(pieces[0])
}

fn width(model: &Model, path: &str) -> f32 {
    let bounds = model.part_bounds(model.part_at(path).unwrap()).unwrap();
    (bounds.max.x - bounds.min.x).abs()
}

#[test]
fn an_occurrence_wears_its_variant() {
    let project = room(
        "chair:make({}, { variant = 'meeting-room-4k2p' }),
		chair:make({ width = 0.62 }, { variant = 'meeting-room-4k2p' }):move(1, 0, 0):named('narrow'),
		chair:make():move(2, 0, 0):named('plain')",
    );
    let made = made(&project);
    let model = &made.reading.model;
    let looks = Places::of(model).looks(&Changes::default());
    for (path, wide) in [("room/chair", 0.7), ("room/narrow", 0.62)] {
        let seat = look(model, &looks, &format!("{path}/seat"));
        assert_eq!((seat.tint, seat.hidden), (Some(RED), false), "{path}");
        let frame = look(model, &looks, &format!("{path}/frame"));
        assert_eq!(frame.roughness.map(|it| it.get()), Some(0.2), "{path}");
        assert!(frame.hidden, "{path}");
        // The settings that are given come over those of the variant, one by one.
        let seat = format!("{path}/seat");
        assert!((width(model, &seat) - wide).abs() < 1e-5, "{path}");
        let seat = model.part_bounds(model.part_at(&seat).unwrap()).unwrap();
        assert!((seat.min.y - 0.5).abs() < 0.03, "{path}: {seat:?}");
    }
    for part in ["seat", "frame"] {
        let plain = look(model, &looks, &format!("room/plain/{part}"));
        assert_eq!(plain, Look::default(), "{part}");
    }
    assert!((width(model, "room/plain/seat") - 0.5).abs() < 1e-5);
    assert_eq!(made.reading.findings, []);
}

#[test]
fn the_assembly_changes_over_the_variant() {
    let made = made(&room("chair:make({}, { variant = 'meeting-room-4k2p' })"));
    let model = &made.reading.model;
    let places = Places::of(model);
    let seen = |target: &Target, settings: Settings| {
        let mut changes = Changes::default();
        changes.put(target.clone(), settings);
        look(model, &places.looks(&changes), "room/chair/seat")
    };
    let tinted = |tint| Settings {
        tint: Some(tint),
        ..Settings::default()
    };
    let near = Target::Object("room/chair/seat".into());
    for target in [&near, &Target::Material("Fabric".into()), &Target::Model] {
        // The widest change of the assembly is over the nearest one of the variant.
        assert_eq!(seen(target, tinted(Said::To(BLUE))).tint, Some(BLUE));
        assert_eq!(seen(target, tinted(Said::AsOpened)).tint, Some(RED));
        // What the assembly does not say is still that of the variant.
        let other = Settings {
            metallic: Share::new(1.0).map(Said::To),
            ..Settings::default()
        };
        assert_eq!(seen(target, other).tint, Some(RED));
    }
}

#[test]
fn an_unknown_variant_names_the_near_one() {
    let error = |things: &str| room(things).model("room.luau").unwrap_err();
    for near in ["meeting", "meeting-room-4k2q"] {
        let error = error(&format!("\nchair:make({{}}, {{ variant = '{near}' }})"));
        let what = format!("chair.luau has no variant \"{near}\": \"meeting-room-4k2p\"?");
        assert_error(&error, ScriptErrorKind::Failed, Some(4), &what);
        assert_eq!(error.what, what);
        assert_eq!(error.file.to_str(), Some("room.luau"));
    }
    // Only a model that a script gives back has a file that a variant can be of.
    let project = room(
        "ka.model({ version = 1, make = function() return ka.point('a') end })
			:make({}, { variant = 'meeting-room-4k2p' })",
    );
    let error = project.model("room.luau").unwrap_err();
    let what = "this model has no variant: only the one that a script gives back has some";
    assert_eq!((error.kind, &*error.what), (ScriptErrorKind::Failed, what));
}
