//! A variant that a script places.

mod common;

use std::fs;

use kassets_core::Model;
use kassets_core::changes::{
    Changes, Look, Looks, PieceTried, Places, Said, Settings, Share, Target, Tint, TriedVariant,
};
use kassets_core::report::{Finding, FindingKind};
use kassets_script::{Asked, Instead, Made, ScriptError, ScriptErrorKind};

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
model = \"chair.kasset\"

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
        "local chair = require('./chair.kasset')
return ka.model({{ version = 1, make = function()
	return ka.part('room', {{ {things} }})
end }})"
    );
    Project::new(&[
        ("room.kasset", &room),
        ("chair.kasset", CHAIR),
        (FILE, MEETING_ROOM),
    ])
}

fn made(project: &Project) -> Made {
    let made = project.model("room.kasset");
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

/// A model is asked for with its extension, and the helper beside it of the same name is another file.
#[test]
fn an_assembly_places_a_kasset() {
    let project = room(
        "chair:make():named('plain'),
		require('./chair').seat:move(1, 0, 0)",
    );
    project.write(
        "chair.luau",
        b"return { seat = ka.part('seat', { ka.box(0.3, 0.05, 0.3) }) }",
    );
    let (made, files) = project.model_with("room.kasset", &Asked::default());
    let model = made.unwrap_or_else(|error| panic!("{error}")).reading.model;
    let near = |path: &str, wide: f32| (width(&model, path) - wide).abs() < 1e-5;
    assert!(near("room/plain/seat", 0.5) && near("room/seat", 0.3));
    let real = |name: &str| project.folder().root().join(name);
    let scripts = [
        real("room.kasset"),
        real("chair.kasset"),
        real("chair.luau"),
    ];
    assert_eq!(files.scripts, scripts);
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
    let error = |things: &str| room(things).model("room.kasset").unwrap_err();
    for near in ["meeting", "meeting-room-4k2q"] {
        let error = error(&format!("\nchair:make({{}}, {{ variant = '{near}' }})"));
        let what = format!("chair.kasset has no variant \"{near}\": \"meeting-room-4k2p\"?");
        assert_error(&error, ScriptErrorKind::Failed, Some(4), &what);
        assert_eq!(error.what, what);
        assert_eq!(error.file.to_str(), Some("room.kasset"));
    }
    // Only a model that a script gives back has a file that a variant can be of.
    let project = room(
        "ka.model({ version = 1, make = function() return ka.point('a') end })
			:make({}, { variant = 'meeting-room-4k2p' })",
    );
    let error = project.model("room.kasset").unwrap_err();
    let what = "this model has no variant: only the one that a script gives back has some";
    assert_eq!((error.kind, &*error.what), (ScriptErrorKind::Failed, what));
}

/// A variant of the chair that says this.
fn variant(says: &str) -> String {
    format!("version = 1\nname = \"Other\"\nmodel = \"chair.kasset\"\n\n{says}")
}

const OTHER: &str = "kassets/variants/other.toml";

#[test]
fn what_a_script_does_not_take_of_a_variant_is_said() {
    let project = room("chair:make({}, { variant = 'other' })");
    let says = "\
[settings]
depth = 1.0
width = 2.0

[[change]]
on = { object = \"chair/seat\" }
texture = { color = \"oak.png\", normal = { elsewhere = '/secret.png' } }

[[change]]
on = { object = \"chair/nowhere\" }
tint = \"#aa0000\"

[[change]]
on = { object = \"chair/seat\", zone = \"Front\" }
steps = [{ region = [0.0, 0.45, 0.1], reach = 0.3 }]
tint = \"#aa0000\"
";
    project.write(OTHER, variant(says).as_bytes());
    project.write("oak.png", b"located, and not read");
    let (made, files) = project.model_with("room.kasset", &Asked::default());
    let made = made.unwrap_or_else(|error| panic!("{error}"));
    let findings = made.reading.findings.iter();
    let said: Vec<_> = findings.map(|it| (it.kind, &*it.what)).collect();
    let kinds: Vec<_> = said.iter().map(|it| it.0).collect();
    let unmet = [FindingKind::SettingUnmet; 2];
    let left = [FindingKind::NotRead; 2];
    assert_eq!(kinds, [&unmet[..], &left].concat(), "{said:?}");
    assert!(said[0].1.contains("\"depth\""), "{said:?}");
    assert!(said[1].1.contains("0.8"), "{said:?}");
    let out = "1 picture is out of the project: it is not worn";
    assert_eq!(said[2].1, out);
    assert!(said[3].1.contains("zones"), "{said:?}");
    let is_there = |it: &Finding| it.place == "the variant other.toml of chair.kasset";
    assert!(made.reading.findings.iter().all(is_there));

    // The nearest value is taken, and the other picture is worn.
    let model = &made.reading.model;
    assert!((width(model, "room/chair/seat") - 0.8).abs() < 1e-5);
    let looks = Places::of(model).looks(&Changes::default());
    let worn = look(model, &looks, "room/chair/seat").texture.unwrap();
    let worn: Vec<_> = worn.files().values().map(|it| it.path()).collect();
    assert_eq!(worn, ["oak.png"]);
    let root = project.folder().root().to_owned();
    assert_eq!(files.variants, [root.join(OTHER)]);
    assert_eq!(files.textures, [root.join("oak.png")]);
}

#[test]
fn a_variant_is_read_once_for_all_its_occurrences() {
    let project = room(
        "chair:make({ width = 0.6 }, { variant = 'meeting-room-4k2p' }),
		chair:make({ width = 0.6 }, { variant = 'meeting-room-4k2p' }):named('same'),
		chair:make({ width = 0.6, height = 0.5 }):named('plain')",
    );
    let (made, files) = project.model_with("room.kasset", &Asked::default());
    let made = made.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(files.variants, [project.folder().root().join(FILE)]);
    let model = &made.reading.model;
    let mesh = |path: &str| model.parts[model.part_at(path).unwrap()].mesh;
    assert!(mesh("room/chair/seat").is_some());
    // What a variant changes is no shape: the plain one has the same.
    for other in ["same", "plain"] {
        assert_eq!(mesh("room/chair/seat"), mesh(&format!("room/{other}/seat")));
    }
    let sources = made.made_of.sources.iter();
    let said: Vec<_> = sources.map(|it| it.variant.as_deref()).collect();
    assert_eq!(said, [None, Some("meeting-room-4k2p"), None]);
}

#[test]
fn a_variant_around_others_is_over_theirs() {
    let project = Project::new(&[
        ("chair.kasset", CHAIR),
        (FILE, MEETING_ROOM),
        (
            "pair.kasset",
            "local chair = require('./chair.kasset')
return ka.model({ version = 1, make = function()
	return ka.part('pair', {
		chair:make({}, { variant = 'meeting-room-4k2p' }):named('left'),
		chair:make({}, { variant = 'meeting-room-4k2p' }):named('right'),
	})
end })",
        ),
        (
            "kassets/variants/blue.toml",
            "version = 1\nname = \"Blue\"\nmodel = \"pair.kasset\"\n
[[change]]\non = { object = \"pair/left/seat\" }\ntint = \"#0000aa\"\n",
        ),
        (
            "room.kasset",
            "local pair = require('./pair.kasset')
return ka.model({ version = 1, make = function()
	return ka.part('room', { pair:make({}, { variant = 'blue' }):named('here') })
end })",
        ),
    ]);
    let made = made(&project);
    let model = &made.reading.model;
    let looks = Places::of(model).looks(&Changes::default());
    let tint = |path: &str| look(model, &looks, path).tint;
    assert_eq!(tint("room/here/left/seat"), Some(BLUE));
    assert_eq!(tint("room/here/right/seat"), Some(RED));
}

#[test]
fn a_variant_that_is_not_there_is_waited_for() {
    let project = room("chair:make({}, { variant = 'other' })");
    let (made, files) = project.model_with("room.kasset", &Asked::default());
    assert!(made.is_err());
    assert_eq!(files.missing, [project.folder().root().join(OTHER)]);
    assert_eq!(files.variants, [] as [std::path::PathBuf; 0]);
    // A name is one of a file of that folder, and leads nowhere else.
    for name in ["../variants/meeting-room-4k2p", "/etc/hostname", "", ".."] {
        let project = room(&format!("chair:make({{}}, {{ variant = '{name}' }})"));
        let (made, files) = project.model_with("room.kasset", &Asked::default());
        assert!(made.is_err(), "{name}");
        assert!(
            files.variants.is_empty() && files.missing.is_empty(),
            "{name}: {files:?}"
        );
    }
}

#[cfg(unix)]
#[test]
fn a_variant_behind_a_link_is_not_read() {
    let project = room("chair:make({}, { variant = 'other' })");
    let away = project.around.path().join("away.toml");
    fs::write(&away, variant("")).unwrap();
    let link = project.folder().root().join(OTHER);
    std::os::unix::fs::symlink(&away, link).unwrap();
    let error = project.model("room.kasset").unwrap_err();
    assert_eq!(error.kind, ScriptErrorKind::Unreadable, "{error}");
    let start = "the variant \"other\" of chair.kasset: ";
    assert!(error.what.starts_with(start), "{error}");
    let root = project.folder().root().display().to_string();
    assert!(!error.what.contains(&root), "{error}");
}

#[test]
fn a_run_places_a_hundred_variants_at_most() {
    let places = |count: usize| {
        let project = room(&format!(
            "(function()
	local all = {{}}
	for i = 1, {count} do table.insert(all, chair:make({{}}, {{ variant = 'v' .. i }}):named('c' .. i)) end
	return ka.part('all', all)
end)()"
        ));
        for i in 1..=count {
            let file = format!("kassets/variants/v{i}.toml");
            project.write(&file, variant("").as_bytes());
        }
        project.model("room.kasset")
    };
    assert!(places(100).is_ok());
    let error = places(101).unwrap_err();
    assert_eq!(error.what, "more than 100 variants are placed");
}

/// What a hall of so many times this model, each under the variant that says this, ends with.
fn hall(times: usize, many: &str, says: &str) -> Result<Made, ScriptError> {
    let hall = format!(
        "local many = require('./many.kasset')
return ka.model({{ version = 1, make = function()
	local all = {{}}
	for i = 1, {times} do table.insert(all, many:make({{}}, {{ variant = 'dusty' }}):named('m' .. i)) end
	return ka.part('hall', all)
end }})"
    );
    let says = format!("version = 1\nname = \"Dusty\"\nmodel = \"many.kasset\"\n\n{says}");
    let project = Project::new(&[
        ("hall.kasset", &hall),
        ("many.kasset", many),
        ("kassets/variants/dusty.toml", &says),
    ]);
    project.model("hall.kasset")
}

fn assert_too_many(ended: Result<Made, ScriptError>) {
    let error = ended.unwrap_err();
    assert_eq!(error.kind, ScriptErrorKind::TooMuchMemory);
    let what = "the variants that are placed change too many parts";
    assert_eq!(error.what, what);
}

/// All that a place may have of them.
fn layers() -> String {
    let layer = |id| format!("[[change.layer]]\nid = {id}\nname = \"Dust\"\ntint = \"#aa0000\"\n");
    let layers: String = (1..=64).map(layer).collect();
    format!("[[change]]\non = {{ object = \"many\" }}\n{layers}")
}

/// Each part it is put on has its own of them.
#[test]
fn the_layers_of_a_variant_count_for_each_part() {
    let many = "\
local block = ka.box(1, 1, 1)
return ka.model({ version = 1, make = function()
	local all = {}
	for i = 1, 1000 do table.insert(all, ka.part('p' .. i, { block })) end
	return ka.part('many', all)
end })";
    assert!(hall(30, many, &layers()).is_ok());
    assert_too_many(hall(31, many, &layers()));
}

/// What is tried on a piece is said to be of that piece, for it to be let go of.
#[test]
fn a_tried_variant_that_changes_too_many_parts_is_said_with_its_piece() {
    let hall = "\
local many = require('./many.kasset')
return ka.model({ version = 1, make = function()
	local all = {}
	for i = 1, 31 do
		local own = if i < 31 then many:make({}, { variant = 'dusty' }) else many:make()
		table.insert(all, own:named('m' .. i))
	end
	return ka.part('hall', all)
end })";
    let many = "\
local block = ka.box(1, 1, 1)
return ka.model({ version = 1, make = function()
	local all = {}
	for i = 1, 1000 do table.insert(all, ka.part('p' .. i, { block })) end
	return ka.part('many', all)
end })";
    let says = format!(
        "version = 1\nname = \"Dusty\"\nmodel = \"many.kasset\"\n\n{}",
        layers()
    );
    let project = Project::new(&[
        ("hall.kasset", hall),
        ("many.kasset", many),
        ("kassets/variants/dusty.toml", &says),
    ]);
    assert!(project.model("hall.kasset").is_ok());
    let dusty = TriedVariant::Named("dusty".into());
    let tried = [("hall/m31".to_owned(), PieceTried::from(dusty))];
    let asked = Asked {
        placed: Instead::of_trial(&tried.into()),
        ..Asked::default()
    };
    let error = project.model_with("hall.kasset", &asked).0.unwrap_err();
    assert_eq!(error.placed.as_deref(), Some("hall/m31"));
    assert_too_many(Err(error));
}

/// So does each material of a part.
#[test]
fn the_layers_of_a_variant_count_for_each_material() {
    let many = "\
local all = {}
for i = 1, 1000 do
	table.insert(all, ka.box(1, 1, 1):paint(ka.material('m' .. i, { roughness = 0.5 })))
end
return ka.model({ version = 1, make = function() return ka.part('many', all) end })";
    assert!(hall(30, many, &layers()).is_ok());
    assert_too_many(hall(31, many, &layers()));
}

#[test]
fn a_variant_of_long_names_counts_for_its_bytes() {
    let many = "\
return ka.model({ version = 1, make = function()
	return ka.part('many', { ka.box(1, 1, 1) })
end })";
    let name = "n".repeat(2 << 20);
    let says = format!("[[change]]\non = {{ object = \"{name}\" }}\nhidden = true\n");
    assert!(hall(200, many, &says).is_ok());
    assert_too_many(hall(300, many, &says));
}
