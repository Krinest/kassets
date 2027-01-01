//! What an occurrence was made with: every setting of its script, and where its value comes from. Then one
//! that is made again in its place, with what is tried on it.

mod common;

use std::collections::BTreeMap;

use kassets_core::Model;
use kassets_core::changes::{Choices, Given, PieceTried, Trial, TriedVariant};
use kassets_core::made_of::{MadeWith, Source, ValueFrom};
use kassets_script::motions::{Runs, note};
use kassets_script::{
    Again, Asked, Instead, Made, ScriptError, ScriptErrorKind, Stop, Untried, choose_placed,
    put_placed,
};

use common::Project;

/// A tray in two groups, whose lid is not read, and that holds a cup that stays in its script.
const TRAY: &str = "\
local cup = ka.model({ version = 1, settings = { ka.length('high', 0.1, { min = 0.05, max = 0.3 }) }, make = function(c)
	return ka.part('cup', { ka.box(0.1, c.high, 0.1) })
end })
return ka.model({
	version = 1,
	settings = {
		ka.length('width', 0.8, { min = 0.4, max = 2, group = 'Size' }),
		ka.length('length', 0.4, { min = 0.2, max = 1, group = 'Size' }),
		ka.choice('wood', 'oak', { 'oak', 'walnut' }, { colours = { oak = '#b98f5d' } }),
		ka.switch('lid', false),
	},
	make = function(s)
		local wood = s.wood
		return ka.part('tray', { ka.box(s.width, 0.02, s.length), cup:make():named('cup') })
	end,
})
";

/// Narrower and longer.
const NARROW: &str = "\
version = 1
name = \"Narrow\"
model = \"tray.kasset\"

[settings]
width = 0.5
length = 0.6
";

/// A tray placed twice, with other values, and a file.
const ROOM: &str = "\
local tray = require('./tray.kasset')
local stool = ka.file('./stool.glb')
return ka.model({ version = 1, make = function()
	return ka.part('room', {
		tray:make({ width = 1.2 }):named('wide'),
		tray:make({ width = 1.5 }):move(2, 0, 0):named('wider'),
		tray:make({ width = 1.2 }, { variant = 'narrow' }):move(4, 0, 0):named('narrow'),
		stool:make():move(6, 0, 0),
	})
end })
";

const STOOL: &[u8] =
    include_bytes!("../../kassets-core/tests/projects/0.5.0/project/furniture/stool-low.glb");

fn made() -> Made {
    let project = Project::new(&[
        ("room.kasset", ROOM),
        ("tray.kasset", TRAY),
        ("kassets/variants/narrow.toml", NARROW),
    ]);
    project.write("stool.glb", STOOL);
    let made = project.model("room.kasset");
    made.unwrap_or_else(|error| panic!("{error}"))
}

/// The source of that script and line, given that variant and those settings.
#[track_caller]
fn source<'a>(
    made: &'a Made,
    script: &str,
    line: Option<u32>,
    variant: Option<&str>,
    given: &[(&str, Given)],
) -> &'a Source {
    let given: Vec<(String, Given)> = given
        .iter()
        .map(|(n, v)| (n.to_string(), v.clone()))
        .collect();
    let sources = made.made_of.sources.iter();
    let mut found = sources.filter(|it| {
        it.file.is_none()
            && it.script.ends_with(script)
            && it.line == line
            && it.variant.as_deref() == variant
            && it.settings == given
    });
    let one = found
        .next()
        .unwrap_or_else(|| panic!("{:#?}", made.made_of.sources));
    assert!(found.next().is_none(), "{script} twice");
    one
}

/// Each setting with its value, whether it was read and where the value comes from.
fn made_with(source: &Source) -> Vec<(&str, Given, bool, ValueFrom)> {
    let all = source
        .made_with
        .settings
        .iter()
        .zip(&source.made_with.values);
    let said =
        all.map(|(setting, it)| (setting.name.as_str(), it.value.clone(), it.is_read, it.from));
    said.collect()
}

#[test]
fn an_occurrence_says_the_settings_it_was_not_given() {
    let made = made();
    let width = |width: f64| [("width", Given::Number(width))];
    let wide = source(&made, "tray.kasset", None, None, &width(1.2));
    // In the order and the groups of its script, as its own tab says them.
    let settings = &wide.made_with.settings;
    let groups: Vec<_> = settings.iter().map(|it| it.group.as_deref()).collect();
    assert_eq!(groups, [Some("Size"), Some("Size"), None, None]);
    assert_eq!(settings[2].colours.len(), 1);
    let oak = Given::Word("oak".into());
    assert_eq!(
        made_with(wide),
        [
            ("width", Given::Number(1.2), true, ValueFrom::Given),
            ("length", Given::Number(0.4), true, ValueFrom::Script),
            ("wood", oak.clone(), true, ValueFrom::Script),
            ("lid", Given::Switch(false), false, ValueFrom::Script),
        ]
    );
    // Read again with other values, it says its own.
    let wider = source(&made, "tray.kasset", None, None, &width(1.5));
    assert_eq!(
        made_with(wider)[0],
        ("width", Given::Number(1.5), true, ValueFrom::Given)
    );
    // The settings of one script are held once.
    assert!(std::sync::Arc::ptr_eq(settings, &wider.made_with.settings));

    // The cup is in the tray, and stays in its script: it was given nothing.
    let cup = source(&made, "tray.kasset", Some(1), None, &[]);
    let high = ("high", Given::Number(0.1), true, ValueFrom::Script);
    assert_eq!(made_with(cup), [high]);

    // The room declares none, and a file has none.
    assert_eq!(made_with(source(&made, "room.kasset", None, None, &[])), []);
    let sources = made.made_of.sources.iter();
    let file = sources.filter(|it| it.file.is_some()).collect::<Vec<_>>();
    assert_eq!(file.len(), 1);
    assert_eq!(made_with(file[0]), []);
}

#[test]
fn a_value_says_where_it_comes_from() {
    let made = made();
    let given = [("width", Given::Number(1.2))];
    let narrow = source(&made, "tray.kasset", None, Some("narrow"), &given);
    // What is given beside the variant comes over it.
    assert_eq!(
        made_with(narrow),
        [
            ("width", Given::Number(1.2), true, ValueFrom::Given),
            ("length", Given::Number(0.6), true, ValueFrom::Variant),
            ("wood", Given::Word("oak".into()), true, ValueFrom::Script),
            ("lid", Given::Switch(false), false, ValueFrom::Script),
        ]
    );
}

/// A lamp as high as it is asked, whose arm may be left out, and whose foot goes in the ground.
const LAMP: &str = "\
return ka.model({
	version = 1,
	settings = {
		ka.length('high', 3, { min = 2, max = 6 }),
		ka.switch('arm', true),
		ka.length('sunk', 0, { min = 0, max = 1 }),
		ka.whole('knobs', 0, { min = 0, max = 200 }),
	},
	make = function(s)
		if s.high > 5 then error('too high to stand') end
		local things = { ka.box(0.1, s.high, 0.1):move(0, s.high / 2, 0) }
		if s.arm then
			table.insert(things, ka.part('arm', { ka.box(0.6, 0.05, 0.05):move(0.3, 0, 0) }):move(0, s.high, 0))
		end
		for i = 1, s.knobs do
			table.insert(things, ka.box(0.02, 0.02, 0.02):move(0.1, i / 100, 0))
		end
		return ka.part('lamp', things):move(0, -s.sunk, 0)
	end,
})
";

/// Five lamps of one `:make`, and a cable at the height that the yard gave them. `lamp_2` is made by
/// `second`, when it is not that one.
fn yard(second: &str) -> String {
    format!(
        "\
local lamp = require('./lamp.kasset')
return ka.model({{
	version = 1,
	settings = {{ ka.length('high', 3, {{ min = 2, max = 6 }}), ka.length('slide', 0, {{ min = 0, max = 4 }}) }},
	motions = {{ ka.motion('slide', 'slide', 0, 4, {{ seconds = 2 }}) }},
	make = function(s)
		local one = lamp:make({{ high = s.high }})
		local things = {{ ka.part('cable', {{ ka.box(10, 0.02, 0.02) }}):move(0, s.high, 0) }}
		for i = 1, 5 do
			local own = if i == 2 then {second} else one
			table.insert(things, own:turn('y', 11 * i):mirror('x'):move(2 * i + s.slide, 0, 0.3):named('lamp_' .. i))
		end
		return ka.part('yard', things)
	end,
}})
"
    )
}

/// The line of `yard` that makes the five lamps.
const MADE_AT: u32 = 7;

fn yard_project(second: &str) -> Project {
    Project::new(&[("yard.kasset", &yard(second)), ("lamp.kasset", LAMP)])
}

/// What is typed for the settings of some occurrences: a key, a name and a value for each.
fn trying(all: &[(&str, &str, &str)]) -> Asked {
    let mut placed: BTreeMap<String, Instead> = BTreeMap::new();
    for (key, name, value) in all {
        let instead = placed.entry(key.to_string()).or_default();
        instead.typed.insert(name.to_string(), value.to_string());
    }
    Asked {
        placed,
        ..Asked::default()
    }
}

fn try_on(
    project: &Project,
    script: &str,
    all: &[(&str, &str, &str)],
) -> Result<Made, ScriptError> {
    project.model_with(script, &trying(all)).0
}

#[track_caller]
fn right(made: Result<Made, ScriptError>) -> Made {
    made.unwrap_or_else(|error| panic!("{error}"))
}

#[track_caller]
fn again<'a>(made: &'a Made, key: &str) -> &'a Again {
    match made.tried.get(key) {
        Some(Ok(again)) => again,
        other => panic!("{key}: {other:?}"),
    }
}

#[track_caller]
fn part(model: &Model, path: &str) -> usize {
    model
        .part_at(path)
        .unwrap_or_else(|| panic!("no {path} in {:?}", paths(model)))
}

fn paths(model: &Model) -> Vec<String> {
    let parts = 0..model.parts.len();
    parts.map(|at| model.part_path(at)).collect()
}

/// How high what a part shows itself is.
#[track_caller]
fn height(model: &Model, path: &str) -> f32 {
    let mesh = model.parts[part(model, path)].mesh.expect("a mesh");
    let bounds = model.meshes[mesh].bounds().expect("a box");
    bounds.max.y - bounds.min.y
}

/// The value of a setting, and where it comes from.
#[track_caller]
fn value(made_with: &MadeWith, name: &str) -> (Given, ValueFrom) {
    let mut all = made_with.settings.iter().zip(&made_with.values);
    let (_, made) = all.find(|(it, _)| it.name == name).expect(name);
    (made.value.clone(), made.from)
}

#[test]
fn one_occurrence_is_tried_with_other_settings_in_its_place() {
    let project = yard_project("one");
    let plain = right(project.model("yard.kasset"));
    assert!(plain.tried.is_empty());
    let asked = [
        ("yard/lamp_2", "high", "4"),
        ("yard/lamp_2", "arm", "false"),
    ];
    let made = right(try_on(&project, "yard.kasset", &asked));
    let (before, now) = (&plain.reading.model, &made.reading.model);

    assert_eq!(height(before, "yard/lamp_2"), 3.0);
    assert_eq!(height(now, "yard/lamp_2"), 4.0);
    // To the last bit, and under the same key.
    let place = |model: &Model| model.parts[part(model, "yard/lamp_2")].local;
    assert_eq!(place(now), place(before));
    // The part that these settings take away is the only one that goes.
    let mut left = paths(before);
    left.retain(|path| path != "yard/lamp_2/arm");
    assert_eq!(paths(now), left);

    // It is the model of a script that would write it.
    let written = yard_project("lamp:make({ high = 4, arm = false })");
    assert_eq!(*now, right(written.model("yard.kasset")).reading.model);

    let again = again(&made, "yard/lamp_2");
    assert_eq!(again.part, part(now, "yard/lamp_2"));
    let at = again.at.expect("a line");
    assert_eq!(at.line, MADE_AT);
    let script = &made.lines.scripts()[at.script as usize].path;
    assert!(script.ends_with("yard.kasset"), "{script:?}");
    // The lines of the assembly still lead to it.
    let mut lines = made.lines.of_part(again.part).flat_map(|it| it.iter());
    assert!(lines.any(|line| *line == at));
}

#[test]
fn the_others_of_its_source_stay_as_they_are() {
    let project = yard_project("one");
    let plain = right(project.model("yard.kasset"));
    let made = right(try_on(
        &project,
        "yard.kasset",
        &[("yard/lamp_2", "high", "4")],
    ));
    let (before, now) = (&plain.reading.model, &made.reading.model);
    let mut shared = Vec::new();
    for path in paths(before) {
        if path.starts_with("yard/lamp_2") {
            continue;
        }
        let [was, is] = [before, now].map(|model| &model.parts[part(model, &path)]);
        assert_eq!((was.local, was.world), (is.local, is.world), "{path}");
        let was = was.mesh.map(|mesh| &before.meshes[mesh]);
        assert_eq!(was, is.mesh.map(|mesh| &now.meshes[mesh]), "{path}");
        if path.starts_with("yard/lamp_") && !path.ends_with("arm") {
            shared.push(is.mesh);
        }
    }
    // The four of them still have one mesh.
    assert_eq!(shared.len(), 4);
    assert!(shared.iter().all(|mesh| *mesh == shared[0]), "{shared:?}");

    // They are one source, and the one that is tried is another.
    let source = |at: usize| made.made_of.parts[at].as_ref().map(|ranks| ranks[0]);
    let own = source(part(now, "yard/lamp_2"));
    let others = [1, 3, 4, 5].map(|at| source(part(now, &format!("yard/lamp_{at}"))));
    assert!(
        others
            .iter()
            .all(|other| *other == others[0] && *other != own)
    );

    // A copy that is held by another part is another occurrence.
    let row = "\
local yard = require('./yard.kasset')
return ka.model({ version = 1, make = function()
	local one = yard:make()
	return ka.part('street', { one:named('north'), one:move(0, 0, 9):named('south') })
end })
";
    project.write("street.kasset", row.as_bytes());
    let key = "street/north/lamp_1";
    let made = right(try_on(&project, "street.kasset", &[(key, "high", "4")]));
    let model = &made.reading.model;
    assert_eq!(height(model, key), 4.0);
    assert_eq!(height(model, "street/south/lamp_1"), 3.0);
    assert_eq!(height(model, "street/north/lamp_2"), 3.0);
}

#[test]
fn what_the_assembly_computed_does_not_follow_and_it_is_said() {
    let project = yard_project("one");
    let made = right(try_on(
        &project,
        "yard.kasset",
        &[("yard/lamp_2", "high", "4")],
    ));
    let model = &made.reading.model;
    let cable = model.parts[part(model, "yard/cable")].local;
    assert_eq!(cable.w_axis.y, 3.0);

    // What the assembly gave is beside what is tried, for whoever says it.
    let again = again(&made, "yard/lamp_2");
    let (three, four) = (Given::Number(3.0), Given::Number(4.0));
    assert_eq!(value(&again.given, "high"), (three, ValueFrom::Given));
    assert_eq!(value(&again.tried, "high"), (four, ValueFrom::Given));
    // What is not tried is as it was.
    let arm = (Given::Switch(true), ValueFrom::Script);
    assert_eq!(value(&again.given, "arm"), arm);
    assert_eq!(value(&again.tried, "arm"), arm);
}

/// The root of the lamp is not where it was, in an assembly that turns it, moves it and mirrors it.
#[test]
fn an_occurrence_whose_root_moved_goes_where_the_script_would_put_it() {
    for (before, now) in [("0", "0.35"), ("0.1", "0.35"), ("0.35", "0")] {
        let project = yard_project(&format!("lamp:make({{ sunk = {before} }})"));
        let asked = [("yard/lamp_2", "sunk", now)];
        let made = right(try_on(&project, "yard.kasset", &asked));
        let written = yard_project(&format!("lamp:make({{ sunk = {now} }})"));
        let written = right(written.model("yard.kasset"));
        let (made, written) = (&made.reading.model, &written.reading.model);
        assert_eq!(paths(made), paths(written));
        assert_eq!(made.meshes, written.meshes, "the mirror is in the shapes");
        for (one, other) in made.parts.iter().zip(&written.parts) {
            let is_there = one.world.abs_diff_eq(other.world, 1e-6);
            assert!(is_there, "{}: {} and {}", one.name, one.world, other.world);
        }
    }
}

#[test]
fn an_occurrence_inside_another_one_is_tried_with_it() {
    let gate = "\
local lamp = require('./lamp.kasset')
return ka.model({
	version = 1,
	settings = { ka.length('wide', 2, { min = 1, max = 5 }) },
	make = function(s)
		return ka.part('gate', { ka.box(s.wide, 0.2, 0.2), lamp:make():move(s.wide, 0, 0) })
	end,
})
";
    let two = "\
local gate = require('./gate.kasset')
return ka.model({ version = 1, make = function()
	local one = gate:make()
	return ka.part('two', { one:named('left'), one:move(0, 0, 4):named('right') })
end })
";
    let project = Project::new(&[
        ("two.kasset", two),
        ("gate.kasset", gate),
        ("lamp.kasset", LAMP),
    ]);
    let asked = [("two/left", "wide", "4"), ("two/left/lamp", "high", "5")];
    let made = right(try_on(&project, "two.kasset", &asked));
    let model = &made.reading.model;
    // The lamp is that of the gate that is tried.
    let lamp = &model.parts[part(model, "two/left/lamp")];
    assert_eq!(lamp.local.w_axis.x, 4.0);
    assert_eq!(height(model, "two/left/lamp"), 5.0);
    let other = &model.parts[part(model, "two/right/lamp")];
    assert_eq!(other.local.w_axis.x, 2.0);
    assert_eq!(height(model, "two/right/lamp"), 3.0);
    let line = again(&made, "two/left/lamp").at.expect("a line");
    let script = &made.lines.scripts()[line.script as usize].path;
    assert!(script.ends_with("gate.kasset"), "{script:?}");
}

/// The key is that of the outer model: its settings are those that are tried.
#[test]
fn an_occurrence_that_is_given_back_as_it_is_is_tried_by_the_outer_one() {
    let tall = "\
local lamp = require('./lamp.kasset')
return ka.model({
	version = 1,
	settings = { ka.length('tall', 4, { min = 2, max = 6 }) },
	make = function(s) return lamp:make({ high = s.tall }) end,
})
";
    let pair = "\
local tall = require('./tall.kasset')
return ka.model({ version = 1, make = function()
	return ka.part('pair', { tall:make():named('one'), tall:make():move(2, 0, 0):named('other') })
end })
";
    let project = Project::new(&[
        ("pair.kasset", pair),
        ("tall.kasset", tall),
        ("lamp.kasset", LAMP),
    ]);
    let made = right(try_on(
        &project,
        "pair.kasset",
        &[("pair/one", "tall", "5")],
    ));
    let model = &made.reading.model;
    assert_eq!(height(model, "pair/one"), 5.0);
    assert_eq!(height(model, "pair/other"), 4.0);
    let error = try_on(&project, "pair.kasset", &[("pair/one", "high", "5")]).unwrap_err();
    assert_eq!(error.kind, ScriptErrorKind::Refused, "{error}");
    assert!(error.what.contains("\"tall\""), "{error}");
}

#[test]
fn a_key_that_no_occurrence_has_is_said_and_the_model_is_there() {
    let project = yard_project("one");
    let asked = [
        ("yard/lamp_9", "high", "4"),
        ("yard/cable", "high", "4"),
        ("yard", "high", "4"),
    ];
    let made = right(try_on(&project, "yard.kasset", &asked));
    let plain = right(project.model("yard.kasset"));
    assert_eq!(made.reading.model, plain.reading.model);
    let nearest = Untried::NotThere(": \"yard/lamp_1\"?".to_owned());
    assert_eq!(made.tried["yard/lamp_9"], Err(nearest));
    assert_eq!(made.tried["yard/cable"], Err(Untried::NotGiven));
    assert_eq!(made.tried["yard"], Err(Untried::Itself));
}

#[test]
fn what_an_occurrence_does_not_take_is_said_with_its_key() {
    let project = yard_project("one");
    let error = |name: &str, value: &str| {
        let made = try_on(&project, "yard.kasset", &[("yard/lamp_2", name, value)]);
        let error = made.unwrap_err();
        assert_eq!(error.placed.as_deref(), Some("yard/lamp_2"), "{error}");
        assert!(error.to_string().contains("yard/lamp_2: "), "{error}");
        error
    };
    // The settings are those of its model, and not those of the yard.
    let unknown = error("slide", "1");
    assert_eq!(unknown.kind, ScriptErrorKind::Refused);
    assert!(unknown.what.contains("\"knobs\""), "{unknown}");
    assert_eq!(error("high", "9").kind, ScriptErrorKind::Refused);
    // One of its script has its line.
    let failed = error("high", "5.5");
    assert_eq!(failed.kind, ScriptErrorKind::Failed);
    assert_eq!(
        (failed.file.to_str(), failed.line),
        (Some("lamp.kasset"), Some(10))
    );
    assert!(failed.what.contains("too high to stand"), "{failed}");

    // What was kept is no error: the nearest is used, and said.
    let mut kept = Choices::default();
    kept.put("high", Some(Given::Number(1.0)), &[]);
    let instead = Instead {
        kept,
        ..Instead::default()
    };
    let asked = Asked {
        placed: [("yard/lamp_2".to_owned(), instead)].into(),
        ..Asked::default()
    };
    let made = right(project.model_with("yard.kasset", &asked).0);
    assert_eq!(height(&made.reading.model, "yard/lamp_2"), 2.0);
    let unmet = &again(&made, "yard/lamp_2").unmet;
    assert_eq!(unmet.len(), 1);
    assert_eq!(unmet[0].used, Some(Given::Number(2.0)));
}

/// What the script gave was judged as it made it: what is tried comes after.
#[test]
fn what_is_tried_counts_in_the_limits_of_the_model() {
    let mut project = yard_project("one");
    let plain = right(project.model("yard.kasset")).reading.model;
    let shown = plain.parts.iter().filter_map(|part| part.mesh);
    let shown = shown.map(|mesh| plain.meshes[mesh].triangle_count() as u64);
    project.limits.shown = shown.sum();
    right(project.model("yard.kasset"));
    let error = try_on(&project, "yard.kasset", &[("yard/lamp_2", "knobs", "1")]).unwrap_err();
    assert_eq!(error.kind, ScriptErrorKind::TooMuchMemory, "{error}");
    assert!(error.what.contains("the model shows"), "{error}");
}

/// The assembly moves the one that is tried as the others.
#[test]
fn a_movement_of_the_assembly_takes_along_what_is_tried() {
    let project = yard_project("one");
    // Its root is not where it was either.
    let asked = trying(&[
        ("yard/lamp_2", "high", "4"),
        ("yard/lamp_2", "sunk", "0.35"),
    ]);
    let rest = right(project.model_with("yard.kasset", &asked).0);
    let run = |asked: &Asked| project.model_with("yard.kasset", asked).0;
    let noted = note(
        &rest.motions[0],
        &rest,
        &asked,
        &Stop::default(),
        &mut Runs::new(1),
        run,
    );
    let noted = noted.unwrap_or_else(|error| panic!("{error}"));
    let model = &rest.reading.model;
    let moving: Vec<String> = noted
        .tracks
        .iter()
        .map(|it| model.part_path(it.part))
        .collect();
    let lamps: Vec<String> = (1..=5).map(|at| format!("yard/lamp_{at}")).collect();
    assert_eq!(moving, lamps);
    for track in &noted.tracks {
        let (first, last) = (
            track.translations[0],
            track.translations[track.translations.len() - 1],
        );
        assert!(((last - first).x - 4.0).abs() < 1e-5, "{first} to {last}");
    }
}

/// Higher, with a red arm.
const WORN: &str = "\
version = 1
name = \"Worn\"
model = \"lamp.kasset\"

[settings]
high = 4

[[change]]
on = { object = \"lamp/arm\" }
tint = \"#aa0000\"
";

/// Without its arm, which is there and hidden.
const BARE: &str = "\
version = 1
name = \"Bare\"
model = \"lamp.kasset\"

[[change]]
on = { object = \"lamp/arm\" }
hidden = true
";

const WORN_FILE: &str = "kassets/variants/worn-2k4p.toml";

fn dressed_yard(second: &str) -> Project {
    let project = yard_project(second);
    project.write(WORN_FILE, WORN.as_bytes());
    project.write("kassets/variants/bare.toml", BARE.as_bytes());
    project
}

fn named(file: &str) -> TriedVariant {
    TriedVariant::Named(file.to_owned())
}

/// What a trial says of `lamp_2`.
fn kept(variant: TriedVariant, settings: &[(&str, f64)]) -> Asked {
    let mut tried = PieceTried::from(variant);
    for (name, value) in settings {
        let value = Given::Number(*value);
        tried.settings.put(name, Some(value), &[]);
    }
    Asked {
        placed: Instead::of_trial(&[("yard/lamp_2".to_owned(), tried)].into()),
        ..Asked::default()
    }
}

/// What someone types for the variant of an occurrence.
fn typed(key: &str, variant: TriedVariant) -> Asked {
    let instead = Instead {
        typed_variant: variant,
        ..Instead::default()
    };
    Asked {
        placed: [(key.to_owned(), instead)].into(),
        ..Asked::default()
    }
}

#[test]
fn another_variant_is_tried_on_one_occurrence() {
    let project = dressed_yard("lamp:make()");
    let made = right(
        project
            .model_with("yard.kasset", &kept(named("worn-2k4p"), &[]))
            .0,
    );
    // It is the model of a script that would write it: the tint is on it, and on no other.
    let written = dressed_yard("lamp:make({}, { variant = 'worn-2k4p' })");
    let model = &made.reading.model;
    assert_eq!(*model, right(written.model("yard.kasset")).reading.model);
    assert_eq!(height(model, "yard/lamp_2"), 4.0);
    let dressed: Vec<usize> = model.dressed.iter().map(|it| it.part).collect();
    assert_eq!(dressed, [part(model, "yard/lamp_2")]);

    let tried = again(&made, "yard/lamp_2");
    assert_eq!(tried.variant.as_deref(), Some("worn-2k4p"));
    assert_eq!((&tried.given_variant, &tried.unworn), (&None, &None));
    let number = |value: f64, from| (Given::Number(value), from);
    assert_eq!(value(&tried.given, "high"), number(3.0, ValueFrom::Script));
    assert_eq!(value(&tried.tried, "high"), number(4.0, ValueFrom::Variant));
    assert_eq!(value(&tried.under, "high"), number(4.0, ValueFrom::Variant));

    // What a variant hides is hidden, and one takes the place of the one that the assembly gave.
    let bare = right(
        written
            .model_with("yard.kasset", &kept(named("bare"), &[]))
            .0,
    );
    let hides = dressed_yard("lamp:make({}, { variant = 'bare' })");
    let hides = right(hides.model("yard.kasset")).reading.model;
    assert_eq!(bare.reading.model, hides);
    let given = &again(&bare, "yard/lamp_2").given_variant;
    assert_eq!(given.as_deref(), Some("worn-2k4p"));

    // One that is changed on the disk is seen as it is now.
    let higher = WORN.replace("high = 4", "high = 4.5");
    project.write(WORN_FILE, higher.as_bytes());
    let (made, files) = project.model_with("yard.kasset", &kept(named("worn-2k4p"), &[]));
    assert_eq!(height(&right(made).reading.model, "yard/lamp_2"), 4.5);
    assert_eq!(files.variants, [project.folder().root().join(WORN_FILE)]);
}

#[test]
fn an_occurrence_is_tried_without_its_variant() {
    let project = dressed_yard("lamp:make({}, { variant = 'worn-2k4p' })");
    let plain = dressed_yard("lamp:make()");
    let plain = right(plain.model("yard.kasset")).reading.model;
    for asked in [
        kept(TriedVariant::Without, &[]),
        typed("yard/lamp_2", TriedVariant::Without),
    ] {
        let made = right(project.model_with("yard.kasset", &asked).0);
        assert_eq!(made.reading.model, plain);
        let tried = again(&made, "yard/lamp_2");
        assert_eq!(tried.variant, None);
        assert_eq!(tried.given_variant.as_deref(), Some("worn-2k4p"));
    }
}

#[test]
fn a_setting_that_is_tried_goes_over_the_variant() {
    let project = dressed_yard("lamp:make({ sunk = 0.5 })");
    let asked = kept(named("worn-2k4p"), &[("high", 5.0)]);
    let made = right(project.model_with("yard.kasset", &asked).0);
    let written = dressed_yard("lamp:make({ high = 5, sunk = 0.5 }, { variant = 'worn-2k4p' })");
    let written = right(written.model("yard.kasset")).reading.model;
    assert_eq!(made.reading.model, written);
    let tried = again(&made, "yard/lamp_2");
    let number = |value: f64, from| (Given::Number(value), from);
    assert_eq!(value(&tried.tried, "high"), number(5.0, ValueFrom::Given));
    // Let go of, it goes back to the variant, and not to the script. What the assembly gave stays.
    assert_eq!(value(&tried.under, "high"), number(4.0, ValueFrom::Variant));
    assert_eq!(value(&tried.under, "sunk"), number(0.5, ValueFrom::Given));

    // So the value of the script is one that is tried, and that of the variant leaves nothing, unless what
    // it is made with otherwise is not known.
    let mut trial = Trial::default();
    let mut choose = |high: f64| {
        let high = Given::Number(high);
        assert!(choose_placed(
            &mut trial,
            "yard/lamp_2",
            &tried.under,
            "high",
            high
        ));
        !trial.changes().is_empty()
    };
    assert!(choose(3.0) && !choose(4.0));
    let settings = &tried.under.settings;
    for (given, stays) in [(4.0, 4.0), (9.0, 6.0)] {
        let given = Given::Number(given);
        assert!(put_placed(
            &mut trial,
            "yard/lamp_2",
            settings,
            "high",
            given
        ));
        let high = trial.changes().placed()["yard/lamp_2"].settings.get("high");
        assert_eq!(high, Some(&Given::Number(stays)));
    }

    // What the assembly gives goes over a variant too, as with `:make`.
    let project = dressed_yard("one");
    let made = right(
        project
            .model_with("yard.kasset", &kept(named("worn-2k4p"), &[]))
            .0,
    );
    let tried = again(&made, "yard/lamp_2");
    assert_eq!(value(&tried.tried, "high"), number(3.0, ValueFrom::Given));
    assert_eq!(value(&tried.under, "high"), number(3.0, ValueFrom::Given));
}

#[test]
fn a_variant_that_is_gone_leaves_the_occurrence_as_it_was_placed() {
    let project = dressed_yard("lamp:make({}, { variant = 'bare' })");
    let of_yard = BARE.replace("lamp.kasset", "yard.kasset");
    project.write("kassets/variants/of-yard.toml", of_yard.as_bytes());
    project.write("kassets/variants/broken.toml", b"version = [");
    // One that is gone is said alone: a run for each move of a hand does not look for the one that was meant.
    for (file, says) in [
        ("worn-2k4q", "lamp.kasset has no variant \"worn-2k4q\""),
        ("of-yard", "lamp.kasset has no variant \"of-yard\""),
        ("broken", "the variant \"broken\" of lamp.kasset: "),
    ] {
        let asked = kept(named(file), &[("high", 5.0)]);
        let made = right(project.model_with("yard.kasset", &asked).0);
        let tried = again(&made, "yard/lamp_2");
        let why = tried.unworn.as_deref().unwrap_or_default();
        assert!(why.contains(says), "{file}: {why}");
        assert!(file == "broken" || why.ends_with(says), "{file}: {why}");
        assert_eq!(tried.variant.as_deref(), Some("bare"), "{file}");
        // What is tried on its settings stays.
        assert_eq!(height(&made.reading.model, "yard/lamp_2"), 5.0, "{file}");
    }

    // The assembly may have given none.
    let project = dressed_yard("one");
    let asked = kept(named("worn-2k4q"), &[]);
    let made = right(project.model_with("yard.kasset", &asked).0);
    let tried = again(&made, "yard/lamp_2");
    let why = "it has no variant, as in the assembly: lamp.kasset has no variant \"worn-2k4q\"";
    assert_eq!(tried.unworn.as_deref(), Some(why));
    assert_eq!(tried.variant, None);
}

/// With a setting that its lamp has not.
const ODD: &str = "\
version = 1
name = \"Odd\"
model = \"lamp.kasset\"

[settings]
depth = 1
";

#[test]
fn what_is_wrong_in_a_variant_is_said_while_an_occurrence_wears_it() {
    let project = dressed_yard("lamp:make({}, { variant = 'odd' })");
    project.write("kassets/variants/odd.toml", ODD.as_bytes());
    let said = |asked: &Asked| {
        let made = right(project.model_with("yard.kasset", asked).0);
        let findings = made.reading.findings.into_iter();
        findings.map(|it| it.place).collect::<Vec<_>>()
    };
    let of_odd = ["the variant odd.toml of lamp.kasset"];
    assert_eq!(said(&Asked::default()), of_odd);
    // Its settings alone are tried: it still wears it.
    assert_eq!(
        said(&kept(TriedVariant::AsPlaced, &[("high", 5.0)])),
        of_odd
    );
    for other in [TriedVariant::Without, named("worn-2k4p")] {
        assert!(said(&kept(other.clone(), &[])).is_empty(), "{other:?}");
    }
}

#[test]
fn a_variant_is_tried_on_a_piece_inside_another_one_that_is_tried() {
    let gate = |lamp: &str| {
        format!(
            "\
local lamp = require('./lamp.kasset')
return ka.model({{
	version = 1,
	settings = {{ ka.length('wide', 2, {{ min = 1, max = 5 }}) }},
	make = function(s)
		return ka.part('gate', {{ ka.box(s.wide, 0.2, 0.2), {lamp}:move(s.wide, 0, 0) }})
	end,
}})
"
        )
    };
    let two = |left: &str| {
        format!(
            "\
local gate, dressed = require('./gate.kasset'), require('./dressed.kasset')
return ka.model({{ version = 1, make = function()
	return ka.part('two', {{ {left}:named('left'), gate:make():move(0, 0, 4):named('right') }})
end }})
"
        )
    };
    let made_of = |left: &str, asked: &Asked| {
        let project = Project::new(&[
            ("two.kasset", &two(left)),
            ("gate.kasset", &gate("lamp:make()")),
            (
                "dressed.kasset",
                &gate("lamp:make({}, { variant = 'worn-2k4p' })"),
            ),
            ("lamp.kasset", LAMP),
            (WORN_FILE, WORN),
        ]);
        right(project.model_with("two.kasset", asked).0)
    };
    let mut wide = PieceTried::default();
    let four = Given::Number(4.0);
    wide.settings.put("wide", Some(four), &[]);
    let tried = [
        ("two/left".to_owned(), wide),
        ("two/left/lamp".to_owned(), named("worn-2k4p").into()),
    ];
    let asked = Asked {
        placed: Instead::of_trial(&tried.into()),
        ..Asked::default()
    };
    let made = made_of("gate:make()", &asked);
    // It is the model of scripts that would write both.
    let written = made_of("dressed:make({ wide = 4 })", &Asked::default());
    assert_eq!(made.reading.model, written.reading.model);
    let lamp = again(&made, "two/left/lamp");
    assert_eq!(lamp.variant.as_deref(), Some("worn-2k4p"));
    assert_eq!(height(&made.reading.model, "two/right/lamp"), 3.0);
}

#[test]
fn a_variant_that_is_typed_goes_over_that_of_a_trial() {
    let project = dressed_yard("one");
    project.write("kassets/variants/broken.toml", b"version = [");
    let run = |tried: &str, over: TriedVariant| {
        let mut asked = kept(named(tried), &[]);
        let instead = asked.placed.get_mut("yard/lamp_2").expect("what is tried");
        instead.typed_variant = over;
        project.model_with("yard.kasset", &asked).0
    };
    for (over, wears) in [
        (named("worn-2k4p"), Some("worn-2k4p")),
        (TriedVariant::Without, None),
    ] {
        // That of the trial is not even looked for.
        for tried in ["bare", "worn-2k4q"] {
            let made = right(run(tried, over.clone()));
            let again = again(&made, "yard/lamp_2");
            assert_eq!(again.variant.as_deref(), wears, "{over:?} over {tried}");
            assert_eq!(again.unworn, None, "{over:?} over {tried}");
        }
    }
    let error = run("bare", named("broken")).unwrap_err();
    assert_eq!(error.kind, ScriptErrorKind::Unreadable, "{error}");
    assert_eq!(error.placed.as_deref(), Some("yard/lamp_2"), "{error}");
}

#[test]
fn a_variant_that_is_typed_goes_by_its_name_or_its_file() {
    let project = dressed_yard("one");
    let wears = |asked: &Asked| {
        let made = right(project.model_with("yard.kasset", asked).0);
        again(&made, "yard/lamp_2").variant.clone()
    };
    for given in ["Worn", "worn-2k4p", "worn-2k4p.toml"] {
        let asked = typed("yard/lamp_2", named(given));
        assert_eq!(wears(&asked).as_deref(), Some("worn-2k4p"), "{given}");
    }
    let refused = |given: &str| {
        let asked = typed("yard/lamp_2", named(given));
        let error = project.model_with("yard.kasset", &asked).0.unwrap_err();
        assert_eq!(error.kind, ScriptErrorKind::Refused, "{error}");
        assert_eq!(error.placed.as_deref(), Some("yard/lamp_2"), "{error}");
        error.what
    };
    let near = "lamp.kasset has no variant \"worn\": \"worn-2k4p\"?";
    assert_eq!(refused("worn"), near);
    let twin = "kassets/variants/worn-9z9z.toml";
    project.write(twin, WORN.as_bytes());
    let two = refused("Worn");
    let files = "\"worn-2k4p.toml\" or \"worn-9z9z.toml\"";
    assert!(two.contains(files), "{two}");
}
