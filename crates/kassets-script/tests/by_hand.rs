//! The places that a hand gives to the pieces of a model, in a text that its script asks for.

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::symlink;
use std::sync::Arc;

use kassets_core::Model;
use kassets_core::by_hand::MOST_BYTES;
use kassets_core::changes::{Given, TriedVariant};
use kassets_core::glam::Vec3;
use kassets_core::report::FindingKind;
use kassets_core::solids::Detail;
use kassets_core::typed::Typed;
use kassets_script::{Asked, Files, Instead, Made, ScriptError, ScriptErrorKind, Stop};

use common::{Project, assert_error};

const CRATE: &str = "\
local wood = ka.material('wood', { tint = '#8a5a3c' })
return ka.model({
	version = 1,
	settings = { ka.length('high', 1, { min = 0.5, max = 2 }) },
	make = function(s)
		return ka.part('crate', {
			ka.box(1, s.high, 1):move(0, s.high / 2, 0):paint(wood),
			ka.point('hook'):move(0, s.high, 0),
		})
	end,
})
";

/// A slab and a loop that places crates, one for each metre, on line 9.
const YARD: &str = "\
local crate = require('./crate.kasset')
return ka.model({
	version = 1,
	placed = './yard.placed.toml',
	settings = { ka.whole('crates', 4, { min = 0, max = 12 }) },
	make = function(s)
		local things = { ka.part('slab', { ka.box(8, 0.1, 8) }) }
		for i = 1, s.crates do
			table.insert(things, crate:make():move(i, 0, 0):named('crate_' .. i))
		end
		return ka.part('yard', things)
	end,
})
";

const STOOL: &[u8] =
    include_bytes!("../../kassets-core/tests/projects/0.5.0/project/furniture/stool-low.glb");

/// What a hand wrote, whose first table is at line 3.
fn text(tables: &str) -> String {
    format!("version = 1\n\n{tables}")
}

fn project(tables: &str) -> Project {
    Project::new(&[
        ("yard.kasset", YARD),
        ("crate.kasset", CRATE),
        ("yard.placed.toml", &text(tables)),
    ])
}

/// A yard that holds what is written, and what a hand did to it.
fn holding(things: &str, tables: &str) -> Project {
    let yard = format!(
        "local crate = require('./crate.kasset')
return ka.model({{ version = 1, placed = './yard.placed.toml', make = function()
	return ka.part('yard', {{ {things} }})
end }})"
    );
    let project = project(tables);
    project.write("yard.kasset", yard.as_bytes());
    project
}

#[track_caller]
fn right(made: Result<Made, ScriptError>) -> Made {
    made.unwrap_or_else(|error| panic!("{error}"))
}

fn yard(project: &Project) -> Made {
    right(project.model("yard.kasset"))
}

fn paths(model: &Model) -> Vec<String> {
    (0..model.parts.len())
        .map(|at| model.part_path(at))
        .collect()
}

/// Where the pivot of a part is in the model.
#[track_caller]
fn pivot(model: &Model, path: &str) -> Vec3 {
    let part = model.part_at(path).unwrap_or_else(|| panic!("no {path}"));
    model.parts[part].world.w_axis.truncate()
}

/// What is said of the places: the kind, where, and the sentence. A file that is placed says its own.
fn said(made: &Made) -> Vec<(FindingKind, &str, &str)> {
    let findings = made.reading.findings.iter();
    let findings = findings.filter(|it| it.place.contains(".placed.toml"));
    findings
        .map(|it| (it.kind, it.place.as_str(), it.what.as_str()))
        .collect()
}

fn with_crates(crates: f64) -> Asked {
    Asked {
        settings: BTreeMap::from([("crates".to_owned(), Given::Number(crates))]),
        ..Asked::default()
    }
}

#[test]
fn a_piece_of_a_loop_is_moved_and_the_others_stay() {
    let project = project(
        "[[placed]]\nkey = \"yard/crate_3\"\nat = [0.5, 0, 2]\nturn = 90\nwas = [3, 0, 0]\n",
    );
    let made = yard(&project);
    assert_eq!(said(&made), []);
    let model = &made.reading.model;
    project.write("yard.placed.toml", b"version = 1\n");
    let as_written = yard(&project).reading.model;
    assert_eq!(paths(model), paths(&as_written));
    let moved = model.part_at("yard/crate_3").unwrap();
    for (at, (now, before)) in model.parts.iter().zip(&as_written.parts).enumerate() {
        // It still shares the mesh of the others.
        assert_eq!(now.mesh, before.mesh);
        if at != moved && now.parent != Some(moved) {
            assert_eq!(now, before);
        }
    }
    assert_eq!(pivot(model, "yard/crate_3"), Vec3::new(0.5, 0.0, 2.0));
    // Its +X looks at -Z after a quarter of a turn.
    let turned = model.parts[moved].local.x_axis.truncate();
    assert!(turned.distance(Vec3::NEG_Z) < 1e-6, "{turned}");
    // It is still what `:make` gave.
    let source = made.made_of.parts[moved].as_ref().unwrap()[0];
    assert!(
        made.made_of.sources[source]
            .script
            .ends_with("crate.kasset")
    );

    let [placed] = &made.placed[..] else {
        panic!("{:?}", made.placed);
    };
    assert_eq!((placed.key.as_str(), placed.line), ("yard/crate_3", 3));
    assert_eq!(placed.at, Some([0.5, 0.0, 2.0]));
    assert_eq!(placed.given, Some([3.0, 0.0, 0.0]));
}

#[test]
fn a_piece_put_by_hand_has_its_key_and_its_source() {
    let project = project(
        "\
[[placed]]
key = \"yard/crate_k7m2\"
model = \"./crate.kasset\"
at = [-0.3, 0.8, 0]
settings = { high = 0.5 }
label = \"By the door\"

[[placed]]
key = \"yard/stool_a1b2\"
model = \"./stool.glb\"
at = [0, 0, 3]
",
    );
    project.write("stool.glb", STOOL);
    let (made, files) = project.model_with("yard.kasset", &Asked::default());
    let made = right(made);
    assert_eq!(said(&made), []);
    let model = &made.reading.model;
    // After those of the script, in the order of the text.
    let paths = paths(model);
    let after = paths.iter().position(|it| it == "yard/crate_4").unwrap();
    let added = paths.iter().position(|it| it == "yard/crate_k7m2").unwrap();
    let last = paths.iter().position(|it| it == "yard/stool_a1b2").unwrap();
    assert!(after < added && added < last, "{paths:?}");
    assert_eq!(pivot(model, "yard/crate_k7m2"), Vec3::new(-0.3, 0.8, 0.0));

    let made_of = &made.made_of;
    let source = |part: usize| &made_of.sources[made_of.parts[part].as_ref().unwrap()[0]];
    let of_crate = source(added);
    assert!(of_crate.script.ends_with("crate.kasset"));
    assert_eq!(of_crate.settings, [("high".to_owned(), Given::Number(0.5))]);
    assert_eq!(made_of.labels[added].as_deref(), Some("By the door"));
    let file = source(last).file.as_deref().unwrap();
    assert!(file.ends_with("stool.glb"));

    let real = |name: &str| project.folder().root().join(name);
    assert_eq!(files.placed, [real("yard.placed.toml")]);
    assert_eq!(files.models, [real("stool.glb")]);
    assert_eq!(files.scripts, [real("yard.kasset"), real("crate.kasset")]);
    assert!(files.read().any(|it| *it == real("yard.placed.toml")));
}

#[test]
fn a_piece_taken_away_leaves_the_keys_of_the_others() {
    let things = "crate:make(), crate:make():move(2, 0, 0), crate:make():move(4, 0, 0)";
    let project = holding(things, "[[placed]]\nkey = \"yard/crate\"\ngone = true\n");
    project.write(
        "town.kasset",
        b"local yard = require('./yard.kasset'):make()
return ka.model({ version = 1, make = function()
	return ka.part('town', { yard, yard:point('crate#2/hook') })
end })",
    );
    let made = yard(&project);
    assert_eq!(said(&made), []);
    let model = &made.reading.model;
    assert_eq!(
        paths(model),
        [
            "yard",
            "yard/crate#2",
            "yard/crate#2/hook",
            "yard/crate#3",
            "yard/crate#3/hook"
        ]
    );
    assert_eq!(pivot(model, "yard/crate#2").x, 2.0);
    assert_eq!(made.placed[0].at, None);
    assert_eq!(made.placed[0].given, Some([0.0; 3]));
    // A script finds the points by the same paths.
    let town = right(project.model("town.kasset")).reading.model;
    assert_eq!(pivot(&town, "town/hook"), Vec3::new(2.0, 1.0, 0.0));
}

#[test]
fn a_piece_that_the_script_moved_since_is_said() {
    let moved = |was: &str| {
        let table = "[[placed]]\nkey = \"yard/crate_3\"\nat = [0.5, 0, 2]\n";
        project(&format!("{table}was = {was}\n"))
    };
    let far = moved("[2.6, 0, 0]");
    let made = yard(&far);
    let what = "yard.kasset moved crate_3 since: it stays where it was put by hand";
    assert_eq!(
        said(&made),
        [(FindingKind::MovedSince, "yard.placed.toml:3", what)]
    );
    let there = pivot(&made.reading.model, "yard/crate_3");
    assert_eq!(there, Vec3::new(0.5, 0.0, 2.0));
    // Less than a millimetre is the same place.
    assert_eq!(said(&yard(&moved("[3.0004, 0, 0]"))), []);
    assert_eq!(said(&yard(&moved("[3.001, 0, 0]"))).len(), 1);
    // With another setting, it is not the script that changed.
    let made = right(far.model_with("yard.kasset", &with_crates(5.0)).0);
    assert_eq!(said(&made), []);
}

#[test]
fn a_piece_taken_away_or_turned_that_may_be_another_one_since_is_said() {
    for (does, since) in [
        ("gone = true", "was taken away"),
        ("turn = 15", "was turned by hand"),
        ("settings = { high = 2 }", "was changed by hand"),
    ] {
        let placed = |was: &str| {
            let table = "[[placed]]\nkey = \"yard/crate_3\"\n";
            project(&format!("{table}{does}\n{was}"))
        };
        // As when the loop starts one sooner: the key is that of the one before it.
        let other = placed("was = [4, 0, 0]\n");
        let made = yard(&other);
        let what = format!("yard.kasset moved crate_3 since it {since}: it may be another piece");
        let expected = (FindingKind::MovedSince, "yard.placed.toml:3", what.as_str());
        assert_eq!(said(&made), [expected]);
        // With another setting, it is not the script that changed.
        let made = right(other.model_with("yard.kasset", &with_crates(5.0)).0);
        assert!(said(&made).is_empty(), "{does}");
        // One that is where it was, and one whose text does not say where that is.
        for was in ["was = [3, 0, 0]\n", ""] {
            assert!(said(&yard(&placed(was))).is_empty(), "{does}, {was}");
        }
    }
}

#[test]
fn settings_that_go_to_another_piece_with_its_name_are_said() {
    let names = |first: &str, second: &str| {
        let second = format!("crate:make():move(2, 0, 0):named('{second}')");
        format!("crate:make():named('{first}'), {second}")
    };
    let table = "[[placed]]\nkey = \"yard/post_2\"\nsettings = { high = 2 }\nwas = [2, 0, 0]\n";
    let made = yard(&holding(&names("post_1", "post_2"), table));
    assert_eq!(said(&made), []);
    let made = yard(&holding(&names("post_2", "post_1"), table));
    let what = "yard.kasset moved post_2 since it was changed by hand: it may be another piece";
    let expected = (FindingKind::MovedSince, "yard.placed.toml:3", what);
    assert_eq!(said(&made), [expected]);
    // The rest of the table is put on, and `was` is no place.
    assert_eq!(pivot(&made.reading.model, "yard/post_2"), Vec3::ZERO);
}

#[test]
fn a_place_whose_piece_a_setting_takes_away_sleeps() {
    let project = project("[[placed]]\nkey = \"yard/crate_3\"\nat = [0.5, 0, 2]\n");
    let made = right(project.model_with("yard.kasset", &with_crates(2.0)).0);
    assert_eq!((said(&made), made.placed.len()), (vec![], 0));
    assert!(made.reading.model.part_at("yard/crate_3").is_none());
    // It comes back with it.
    let made = right(project.model_with("yard.kasset", &with_crates(3.0)).0);
    assert_eq!((said(&made), made.placed.len()), (vec![], 1));

    // One that is not there as the script is written is said.
    project.write(
        "yard.placed.toml",
        text("[[placed]]\nkey = \"yard/crate_9\"\nat = [0, 0, 2]\n").as_bytes(),
    );
    let what = "\"yard/crate_9\" is not there with the settings that yard.kasset writes: this place waits for it";
    assert_eq!(
        said(&yard(&project)),
        [(FindingKind::NotPlaced, "yard.placed.toml:3", what)]
    );
}

#[test]
fn a_yard_that_is_placed_has_its_own_places() {
    let project = project("[[placed]]\nkey = \"yard/crate_3\"\nat = [0.5, 0, 2]\n");
    project.write(
        "town.kasset",
        b"local yard = require('./yard.kasset')
return ka.model({ version = 1, placed = './town.placed.toml', make = function()
	return ka.part('town', {
		yard:make():named('north'),
		yard:make({ crates = 2 }):move(20, 0, 0):named('small'),
		yard:make():turn('y', 90):move(40, 0, 0):named('turned'),
	})
end })",
    );
    let table = "[[placed]]\nkey = \"town/north/crate_3\"\nat = [9, 0, 9]\n";
    project.write("town.placed.toml", text(table).as_bytes());
    let made = right(project.model("town.kasset"));
    // The town says nothing of the place that sleeps in the small one.
    let what = "crate_3 is in yard.kasset: open it to move it there";
    assert_eq!(
        said(&made),
        [(FindingKind::NotPlaced, "town.placed.toml:3", what)]
    );
    assert_eq!(made.placed, []);
    let model = &made.reading.model;
    let there = pivot(model, "town/north/crate_3");
    assert_eq!(there, Vec3::new(0.5, 0.0, 2.0));
    assert!(model.part_at("town/small/crate_3").is_none());
    // In what holds it: +X of the yard is -Z of the town, and its +Z is +X.
    let there = pivot(model, "town/turned/crate_3");
    assert!(there.distance(Vec3::new(42.0, 0.0, -0.5)) < 1e-5, "{there}");
}

#[test]
fn a_text_that_places_nothing_is_as_no_line() {
    let project = project("");
    let with = yard(&project);
    project.write(
        "yard.kasset",
        YARD.replace("placed = './yard.placed.toml',", "")
            .as_bytes(),
    );
    let (without, files) = project.model_with("yard.kasset", &Asked::default());
    assert_eq!(right(without).reading.model, with.reading.model);
    assert_eq!(files.placed, Files::default().placed);
}

#[test]
fn a_piece_that_is_tried_keeps_its_place() {
    let project = project(
        "\
[[placed]]
key = \"yard/crate_3\"
at = [0.5, 0, 2]
turn = 15

[[placed]]
key = \"yard/crate_k7m2\"
model = \"./crate.kasset\"
at = [-3, 0, 0]
",
    );
    let before = yard(&project).reading.model;
    let mut instead = Instead::default();
    instead.typed.insert("high".to_owned(), "2".to_owned());
    let keys = ["yard/crate_3", "yard/crate_k7m2"];
    let asked = Asked {
        placed: keys.map(|key| (key.to_owned(), instead.clone())).into(),
        ..Asked::default()
    };
    let made = right(project.model_with("yard.kasset", &asked).0);
    for key in keys {
        assert!(made.tried[key].is_ok(), "{key}: {:?}", made.tried[key]);
        let model = &made.reading.model;
        let at = model.part_at(key).unwrap();
        assert_eq!(model.parts[at].local, before.parts[at].local, "{key}");
        let bounds = model.part_bounds(at).unwrap();
        assert!((bounds.max.y - 2.0).abs() < 1e-5, "{key}: {bounds:?}");
    }
}

/// How high what a piece shows is.
#[track_caller]
fn height(model: &Model, path: &str) -> f32 {
    let part = model.part_at(path).unwrap_or_else(|| panic!("no {path}"));
    let bounds = model.part_bounds(part).unwrap();
    bounds.max.y - bounds.min.y
}

#[test]
fn the_settings_of_one_piece_are_kept_beside_its_place() {
    let kept = "[[placed]]\nkey = \"yard/crate_3\"\nsettings = { high = 2 }\n";
    let project = project(kept);
    let made = yard(&project);
    assert_eq!(said(&made), []);
    // It is the model of a script that would write it: the others stay, and still share their mesh.
    let written = YARD.replace("crate:make()", "crate:make({ high = i == 3 and 2 or 1 })");
    project.write("yard.kasset", written.as_bytes());
    project.write("yard.placed.toml", b"version = 1\n");
    assert_eq!(made.reading.model, yard(&project).reading.model);
    // It is where the script puts it.
    let [placed] = &made.placed[..] else {
        panic!("{:?}", made.placed);
    };
    let there = Some([3.0, 0.0, 0.0]);
    assert_eq!((placed.at, placed.given), (there, there));
    assert_eq!(placed.with.settings.get("high"), Some(&Given::Number(2.0)));

    // Over what the script gives, and under what is tried. With a place, it is there.
    let both = format!("{kept}at = [0.5, 0, 2]\nturn = 90\n");
    let written = YARD.replace("crate:make()", "crate:make({ high = 0.5 })");
    project.write("yard.kasset", written.as_bytes());
    project.write("yard.placed.toml", text(&both).as_bytes());
    let made = yard(&project);
    let model = &made.reading.model;
    assert_eq!(pivot(model, "yard/crate_3"), Vec3::new(0.5, 0.0, 2.0));
    let heights = ["yard/crate_2", "yard/crate_3"].map(|key| height(model, key));
    assert_eq!(heights, [0.5, 2.0]);
    // Its lines are still those of the script, which are gone to from the piece.
    let lines = made.lines.of_part(model.part_at("yard/crate_3").unwrap());
    assert!(lines.flat_map(|calls| calls.iter()).any(|it| it.line == 9));
    let mut instead = Instead::default();
    instead.typed.insert("high".to_owned(), "1.5".to_owned());
    let asked = Asked {
        placed: [("yard/crate_3".to_owned(), instead)].into(),
        ..Asked::default()
    };
    let made = right(project.model_with("yard.kasset", &asked).0);
    let model = &made.reading.model;
    assert_eq!(height(model, "yard/crate_3"), 1.5);
    assert_eq!(pivot(model, "yard/crate_3"), Vec3::new(0.5, 0.0, 2.0));
    let tried = made.tried["yard/crate_3"].as_ref().unwrap();
    assert_eq!(tried.given.values[0].value, Given::Number(2.0));
}

const TALL: &str = "\
version = 1
name = \"Tall\"
model = \"crate.kasset\"

[settings]
high = 2
";

#[test]
fn the_variant_of_a_place_takes_that_of_the_script() {
    let table = "[[placed]]\nkey = \"yard/crate\"\nvariant = ";
    let project = holding("crate:make()", &format!("{table}\"tall-2k4p\"\n"));
    project.write("kassets/variants/tall-2k4p.toml", TALL.as_bytes());
    let made = yard(&project);
    assert_eq!(said(&made), []);
    assert_eq!(height(&made.reading.model, "yard/crate"), 2.0);
    let tall = TriedVariant::Named("tall-2k4p".to_owned());
    assert_eq!(made.placed[0].with.variant, tall);

    // None, where the script gives one.
    let things = "crate:make({}, { variant = 'tall-2k4p' })";
    let project = holding(things, &format!("{table}false\n"));
    project.write("kassets/variants/tall-2k4p.toml", TALL.as_bytes());
    let made = yard(&project);
    assert_eq!(said(&made), []);
    assert_eq!(height(&made.reading.model, "yard/crate"), 1.0);
    assert_eq!(made.placed[0].with.variant, TriedVariant::Without);
}

#[test]
fn a_setting_that_the_model_lost_is_said_and_the_rest_is_put_on() {
    let project = project(
        "\
[[placed]]
key = \"yard/crate_3\"
at = [0.5, 0, 2]
variant = \"gone-1a2b\"
settings = { wide = 2, high = 9 }
",
    );
    let made = yard(&project);
    let said = said(&made);
    let starts = [
        "crate_3: there is no setting \"wide\": there are \"high\"",
        "crate_3: the setting \"high\" is 9: ",
        "crate_3: it has no variant, as in the assembly: ",
    ];
    assert_eq!(said.len(), starts.len(), "{said:?}");
    for ((kind, place, what), start) in said.iter().zip(starts) {
        let of = (*kind, *place);
        assert_eq!(of, (FindingKind::SettingUnmet, "yard.placed.toml:3"));
        assert!(what.starts_with(start), "{what}");
    }
    // The nearest value, in its place.
    let model = &made.reading.model;
    assert_eq!(height(model, "yard/crate_3"), 2.0);
    assert_eq!(pivot(model, "yard/crate_3"), Vec3::new(0.5, 0.0, 2.0));
    let with = &made.placed[0].with;
    assert_eq!(with.settings.get("high"), Some(&Given::Number(2.0)));
    assert_eq!(
        (with.settings.len(), &with.variant),
        (1, &TriedVariant::AsPlaced)
    );
}

#[test]
fn a_model_that_fails_with_what_is_kept_names_the_text() {
    let project = project("[[placed]]\nkey = \"yard/crate_3\"\nsettings = { high = 2 }\n");
    let fails = "make = function(s)\n\t\tif s.high > 1.5 then error('too high to stand') end\n";
    let fails = CRATE.replace("make = function(s)\n", fails);
    project.write("crate.kasset", fails.as_bytes());
    let error = project.model("yard.kasset").unwrap_err();
    assert_eq!(
        error.to_string(),
        "crate.kasset:6: too high to stand (with the settings of yard.placed.toml:3)"
    );
}

#[test]
fn a_setting_that_raises_a_piece_is_no_move_of_its_script() {
    let raised = CRATE.replace("\t\t})\n\tend", "\t\t}):move(0, s.high / 2, 0)\n\tend");
    // Moved before it was made higher, then after.
    for was in ["[3, 0.5, 0]", "[3, 1, 0]"] {
        let project = project(&format!(
            "[[placed]]\nkey = \"yard/crate_3\"\nat = [0.5, 0, 2]\nwas = {was}\nsettings = {{ high = 2 }}\n"
        ));
        project.write("crate.kasset", raised.as_bytes());
        let made = yard(&project);
        assert_eq!(said(&made), [], "{was}");
        assert_eq!(made.placed[0].given, Some([3.0, 1.0, 0.0]));
        let there = pivot(&made.reading.model, "yard/crate_3");
        assert_eq!(there, Vec3::new(0.5, 0.0, 2.0));
    }
}

#[test]
fn a_piece_in_a_group_goes_by_the_group() {
    let project = holding(
        "ka.part('row', { crate:make():named('a') }):turn('y', 90):move(10, 0, 0)",
        "[[placed]]\nkey = \"yard/row/a\"\nat = [2, 0, 0]\n\n\
         [[placed]]\nkey = \"yard/row/b\"\nmodel = \"./crate.kasset\"\nat = [0, 0, 2]\n",
    );
    let model = yard(&project).reading.model;
    let near = |path: &str, wanted: Vec3| {
        let there = pivot(&model, path);
        assert!(there.distance(wanted) < 1e-5, "{path}: {there}");
    };
    near("yard/row/a", Vec3::new(10.0, 0.0, -2.0));
    near("yard/row/b", Vec3::new(12.0, 0.0, 0.0));
}

#[test]
fn what_does_not_go_is_said_once_for_each() {
    let project = holding(
        "ka.part('slab', { ka.box(1, 1, 1) }), crate:make(), ka.file('./stool.glb'):make():named('stool')",
        "\
[[placed]]
key = \"yard/slab\"
at = [0, 0, 0]

[[placed]]
key = \"yard/crate/hook\"
at = [0, 0, 0]

[[placed]]
key = \"yard/stool/seat\"
at = [0, 0, 0]

[[placed]]
key = \"yard\"
at = [0, 0, 0]

[[placed]]
key = \"yard/row/crate_a1b2\"
model = \"./crate.kasset\"

[[placed]]
key = \"yard/crate_c3d4\"
model = \"./crate.kasset\"
settings = { wide = 2 }

[[placed]]
key = \"yard/crate/crate_e5f6\"
model = \"./crate.kasset\"
",
    );
    project.write("stool.glb", STOOL);
    let made = yard(&project);
    let expected = [
        (
            FindingKind::NotPlaced,
            "yard.placed.toml:3",
            "slab is drawn by yard.kasset, not placed",
        ),
        (
            FindingKind::NotPlaced,
            "yard.placed.toml:7",
            "hook is in crate.kasset: open it to move it there",
        ),
        (
            FindingKind::NotPlaced,
            "yard.placed.toml:11",
            "seat is in stool.glb: a file says itself where its parts are",
        ),
        (
            FindingKind::NotPlaced,
            "yard.placed.toml:15",
            "yard is the model itself: what places it says where it is",
        ),
        (
            FindingKind::NotPlaced,
            "yard.placed.toml:19",
            "what holds \"yard/row/crate_a1b2\" is not there with the settings that yard.kasset writes: this place waits for it",
        ),
        (
            FindingKind::SettingUnmet,
            "yard.placed.toml:23",
            "crate_c3d4: there is no setting \"wide\": there are \"high\"",
        ),
        (
            FindingKind::NotPlaced,
            "yard.placed.toml:28",
            "\"crate\" is a model that is placed: a piece is added beside it, or in its own places",
        ),
    ];
    assert_eq!(said(&made), expected);
    assert_eq!(made.placed.len(), 1);
}

#[test]
fn a_text_that_cannot_be_put_on_is_an_error() {
    let table = "[[placed]]\nkey = \"yard/crate_2\"\nmodel = ";
    let error = |tables: &str| project(tables).model("yard.kasset").unwrap_err();

    // On the line of ka.model, with both.
    let given = error(&format!("{table}\"./crate.kasset\"\n"));
    let what = "yard.placed.toml:3: \"yard/crate_2\" is given at yard.kasset:9 too: one of them needs another key";
    assert_error(&given, ScriptErrorKind::Failed, Some(2), what);

    let gone = error(&format!("{table}\"./crat.kasset\"\n"));
    let what = "yard.placed.toml:3: \"./crat.kasset\": the file is not found. If it was renamed, change the line model = \"./crat.kasset\" in yard.placed.toml: yard.kasset requires \"./crate.kasset\"";
    assert_eq!(
        (gone.kind, &*gone.what),
        (ScriptErrorKind::Unreadable, what)
    );
    let itself = error(&format!("{table}\"./yard.kasset\"\n"));
    let what = "yard.placed.toml:3: yard.kasset asks for itself, in a circle";
    assert_eq!(
        (itself.kind, &*itself.what),
        (ScriptErrorKind::Failed, what)
    );
    let helper = error(&format!("{table}\"./crate.luau\"\n"));
    let what = "a .kasset, .glb, .gltf or .fbx file is asked for";
    assert!(helper.what.ends_with(what), "{helper}");

    let torn = error("[[placed]\n");
    assert_eq!(torn.kind, ScriptErrorKind::Unreadable);
    let start = "\"./yard.placed.toml\": line 3: ";
    assert!(torn.what.starts_with(start), "{torn}");
}

#[test]
fn a_model_put_by_hand_that_was_renamed_has_the_name_that_the_script_requires() {
    let table =
        "[[placed]]\nkey = \"yard/block_k7m2\"\nmodel = \"./block.kasset\"\nat = [0, 0, 5]\n";
    let project = project(table);
    // The only one that the script requires may be another model: it is asked.
    project.write("blok2.kasset", CRATE.as_bytes());
    project.write("gate.kasset", CRATE.as_bytes());
    let start = "yard.placed.toml:3: \"./block.kasset\": the file is not found. If it was renamed, change the line model = \"./block.kasset\" in yard.placed.toml";
    let error = |project: &Project| project.model("yard.kasset").unwrap_err().what;
    let now = format!("{start}. yard.kasset requires only \"./crate.kasset\": is it that one?");
    assert_eq!(error(&project), now);
    // Of two, one that is not near is not said: the file that is near by its name is.
    let first = "local crate = require('./crate.kasset')";
    let two = YARD.replace(
        first,
        &format!("{first}\nlocal gate = require('./gate.kasset')"),
    );
    assert_ne!(two, YARD);
    project.write("yard.kasset", two.as_bytes());
    assert_eq!(error(&project), format!("{start}: \"blok2.kasset\"?"));
    // Moved to another folder, it has its name still.
    project.write("parts/block.kasset", CRATE.as_bytes());
    let moved = two.replace("./gate.kasset", "./parts/block.kasset");
    project.write("yard.kasset", moved.as_bytes());
    let now = format!("{start}: yard.kasset requires \"./parts/block.kasset\"");
    assert_eq!(error(&project), now);
    // The line that is said mends it.
    let mended = table.replace("./block.kasset", "./parts/block.kasset");
    project.write("yard.placed.toml", text(&mended).as_bytes());
    assert!(
        yard(&project)
            .reading
            .model
            .part_at("yard/block_k7m2")
            .is_some()
    );
}

#[test]
fn a_text_is_read_as_far_as_a_script_reads() {
    let project = project("");
    let outside = project.around.path().join("out.placed.toml");
    fs::write(outside, "version = 1\n").unwrap();
    let asks = |path: &str| {
        let yard = YARD.replace("./yard.placed.toml", path);
        project.write("yard.kasset", yard.as_bytes());
        let (made, files) = project.model_with("yard.kasset", &Asked::default());
        (made.unwrap_err(), files)
    };
    let (error, files) = asks("../out.placed.toml");
    assert_eq!(error.kind, ScriptErrorKind::Unreadable, "{error}");
    assert_eq!(files.placed, Files::default().placed);
    // One that may come is waited for.
    let (error, files) = asks("./yards.placed.toml");
    let what = "\"./yards.placed.toml\": the file is not found: \"yard.placed.toml\"?";
    assert_eq!(
        (error.kind, &*error.what),
        (ScriptErrorKind::Unreadable, what)
    );
    let waited = project.folder().root().join("yards.placed.toml");
    assert_eq!(files.missing, [waited]);

    project.write("large.placed.toml", "#".repeat((1 << 20) + 1).as_bytes());
    let (error, files) = asks("./large.placed.toml");
    assert_eq!(error.kind, ScriptErrorKind::Unreadable, "{error}");
    assert_eq!(files.placed.len(), 1);
}

#[test]
fn a_text_of_places_of_another_script_is_never_proposed() {
    let asking = |name: &str| {
        format!(
            "return ka.model({{ version = 1, placed = './{name}.placed.toml', make = function()
	return ka.part('{name}', {{ ka.box(1, 1, 1) }})
end }})"
        )
    };
    let project = Project::new(&[
        ("walls.kasset", &asking("walls")),
        ("drums.kasset", &asking("drums")),
        ("drums.placed.toml", "version = 1\n"),
        ("gate.kasset", &asking("wall")),
        ("wall.placed.toml", "version = 1\n"),
    ]);
    let error = || {
        let (made, _) = project.model_with("walls.kasset", &Asked::default());
        made.unwrap_err()
    };
    let what = "\"./walls.placed.toml\": the file is not found. Take the line placed out of the script when \
                no piece is placed any more, or bring the file back";
    let found = error();
    assert_eq!(
        (found.kind, &*found.what),
        (ScriptErrorKind::Unreadable, what)
    );
    // One that no script has.
    project.write("wals.placed.toml", b"version = 1\n");
    let what = "\"./walls.placed.toml\": the file is not found: \"wals.placed.toml\"?";
    assert_eq!(error().what, what);
}

/// A yard that puts down another one, and so on, as many times as that. The last one has no places.
fn chain(count: usize) -> Project {
    let project = Project::new(&[]);
    for at in 0..=count {
        let is_last = at == count;
        let placed = match is_last {
            true => String::new(),
            false => format!("placed = './{at}.placed.toml', "),
        };
        let yard = format!(
            "return ka.model({{ version = 1, {placed}make = function()
	return ka.part('yard', {{}})
end }})"
        );
        project.write(&format!("{at}.kasset"), yard.as_bytes());
        let next = at + 1;
        let table = format!("[[placed]]\nkey = \"yard/next\"\nmodel = \"./{next}.kasset\"\n");
        if !is_last {
            project.write(&format!("{at}.placed.toml"), text(&table).as_bytes());
        }
    }
    project
}

#[test]
fn yards_that_place_yards_without_end_are_refused() {
    let made = right(chain(20).model("0.kasset"));
    assert_eq!(made.reading.model.parts.len(), 21);
    let error = chain(150).model("0.kasset").unwrap_err();
    assert_eq!(error.kind, ScriptErrorKind::Failed, "{error}");
    // Luau may count the calls inside each other before the scripts are.
    let ends = ["more than 100 scripts are asked for", "stack overflow"];
    assert!(ends.iter().any(|end| error.what.contains(end)), "{error}");
}

#[test]
fn a_text_puts_down_no_more_scripts_than_a_run_asks_for() {
    let tables = |count: usize| {
        let tables = (0..count).map(|at| {
            format!("[[placed]]\nkey = \"yard/post_{at}\"\nmodel = \"./{at}.kasset\"\n\n")
        });
        tables.collect::<String>()
    };
    let project = project(&tables(98));
    for at in 0..99 {
        project.write(&format!("{at}.kasset"), CRATE.as_bytes());
    }
    // With the yard and the crate that it asks for.
    assert_eq!(yard(&project).placed.len(), 98);
    project.write("yard.placed.toml", text(&tables(99)).as_bytes());
    let error = project.model("yard.kasset").unwrap_err();
    let what = "yard.placed.toml:395: more than 100 scripts are asked for";
    assert_error(&error, ScriptErrorKind::Failed, Some(2), what);
}

/// The identities of the parts, by their paths.
fn identities(made: &Made) -> BTreeMap<String, String> {
    let model = &made.reading.model;
    let ids = made.made_of.identities(model, &mut { 1 << 20 }).unwrap();
    paths(model).into_iter().zip(ids).collect()
}

#[test]
fn a_piece_taken_away_leaves_the_identities_of_the_others() {
    let named = "crate:make():named('crate', { id = 'post' })";
    for (things, gone, others) in [
        (
            format!("{named}, crate:make(), crate:make()"),
            "yard/crate",
            [("yard/crate#2", "crate"), ("yard/crate#3", "crate#2")].to_vec(),
        ),
        // Those that are before it had their ranks without it.
        (
            format!("crate:make(), crate:make(), {named}, crate:make()"),
            "yard/crate#3",
            [
                ("yard/crate", "crate"),
                ("yard/crate#2", "crate#2"),
                ("yard/crate#4", "crate#3"),
            ]
            .to_vec(),
        ),
    ] {
        let mut before = identities(&yard(&holding(&things, "")));
        assert_eq!(before[gone], "post");
        let inside = format!("{gone}/");
        before.retain(|path, _| path != gone && !path.starts_with(&inside));
        let table = format!("[[placed]]\nkey = \"{gone}\"\ngone = true\n");
        let after = identities(&yard(&holding(&things, &table)));
        assert_eq!(after, before, "{gone}");
        for (path, id) in others {
            assert_eq!(after[path], id, "{path} without {gone}");
        }
    }
}

#[test]
fn an_identity_that_is_there_twice_names_the_text() {
    let add = "[[placed]]\nkey = \"yard/post_a1b2\"\nmodel = \"./crate.kasset\"\nid = \"post\"\n";
    let things = "crate:make():named('crate', { id = 'post' })";
    let start = "yard.placed.toml: in the part \"yard\", two parts have the identity \"post\", given at yard.kasset:3 and at ";
    let refused = |tables: &str| {
        let error = holding(things, tables).model("yard.kasset").unwrap_err();
        assert_eq!(error.kind, ScriptErrorKind::Failed);
        assert!(error.what.starts_with(start), "{error}");
    };
    refused(add);
    // One that is taken away keeps its own: what an engine attached to it is not for another one.
    refused(&format!(
        "{add}\n[[placed]]\nkey = \"yard/crate\"\ngone = true\n"
    ));
}

#[test]
fn two_occurrences_of_a_model_with_places_are_tried_each_with_its_shape() {
    let project = project("[[placed]]\nkey = \"yard/crate\"\nat = [0, 0, 3]\n");
    project.write(
        "yard.kasset",
        b"local crate = require('./crate.kasset')
return ka.model({
	version = 1,
	placed = './yard.placed.toml',
	settings = { ka.length('wide', 2, { min = 1, max = 20 }) },
	make = function(s)
		return ka.part('yard', { ka.box(s.wide, 0.1, 8), crate:make() })
	end,
})",
    );
    project.write(
        "town.kasset",
        b"local yard = require('./yard.kasset')
return ka.model({ version = 1, make = function()
	local yards = {}
	for i = 1, 8 do
		table.insert(yards, yard:make():move(30 * i, 0, 0):named('yard_' .. i))
	end
	return ka.part('town', yards)
end })",
    );
    let key = |at: usize| format!("town/yard_{at}");
    // More than two: a content that is let go of leaves its address to one of those that follow it.
    let placed = (1..=8).map(|at| {
        let mut instead = Instead::default();
        let wide = (at + 2).to_string();
        instead.typed.insert("wide".to_owned(), wide);
        (key(at), instead)
    });
    let asked = Asked {
        placed: placed.collect(),
        ..Asked::default()
    };
    let made = right(project.model_with("town.kasset", &asked).0);
    let model = &made.reading.model;
    for at in 1..=8 {
        let key = key(at);
        assert!(made.tried[&key].is_ok(), "{key}: {:?}", made.tried[&key]);
        let part = &model.parts[model.part_at(&key).unwrap()];
        let bounds = model.meshes[part.mesh.unwrap()].bounds().unwrap();
        let wide = bounds.max.x - bounds.min.x;
        assert!((wide - (at + 2) as f32).abs() < 1e-5, "{key}: {wide}");
        let there = model.part_at(&format!("{key}/crate")).unwrap();
        let there = model.parts[there].local.w_axis.truncate();
        assert_eq!(there, Vec3::new(0.0, 0.0, 3.0), "{key}");
    }
}

#[test]
fn a_text_says_a_hundred_things_then_how_many_more() {
    let unknown = "[[placed]]\nonto = 1\nkey = \"yard/crate_1\"\nturn = 5\n\n";
    let missing: String = (0..149)
        .map(|at| format!("[[placed]]\nkey = \"yard/none_{at}\"\nturn = 5\n\n"))
        .collect();
    let project = project(&format!("{unknown}{missing}"));
    let more = (
        FindingKind::NotPlaced,
        "yard.placed.toml",
        "and 50 more: only the first 100 are said",
    );
    let made = yard(&project);
    let all = said(&made);
    assert_eq!(all.len(), 101);
    assert_eq!(all[0].0, FindingKind::NotRead);
    assert_eq!(all[100], more);
    // The same ones each time it is made.
    project.write(
        "town.kasset",
        b"local yard = require('./yard.kasset')
return ka.model({ version = 1, make = function()
	return ka.part('town', { yard:make():named('north'), yard:make():move(20, 0, 0):named('south') })
end })",
    );
    let made = right(project.model("town.kasset"));
    let all = said(&made);
    assert_eq!((all.len(), all[100]), (101, more));

    // Those of the text alone.
    let unknown = "[[placed]]\nonto = 1\n\n".repeat(60);
    project.write("yard.placed.toml", text(&unknown).as_bytes());
    let made = yard(&project);
    let what = "and 20 more: only the first 100 are said";
    assert_eq!((said(&made).len(), said(&made)[100].2), (101, what));
}

#[test]
fn a_link_leads_to_no_file_of_another_name() {
    let project = Project::new(&[
        ("yard.kasset", YARD),
        ("crate.kasset", CRATE),
        ("Cargo.toml", "[package]\nname = 1\n"),
        ("base.placed.toml", "version = 1\n"),
    ]);
    let real = |name: &str| project.folder().root().join(name);
    let link = real("yard.placed.toml");
    symlink(real("Cargo.toml"), &link).unwrap();
    let (made, files) = project.model_with("yard.kasset", &Asked::default());
    let error = made.unwrap_err();
    let what = "\"./yard.placed.toml\": it is a link to a file whose name does not end with \".placed.toml\"";
    assert_eq!(
        (error.kind, &*error.what),
        (ScriptErrorKind::Unreadable, what)
    );
    assert_eq!(files.placed, Files::default().placed);

    // Another file of places is one.
    fs::remove_file(&link).unwrap();
    symlink(real("base.placed.toml"), &link).unwrap();
    let (made, files) = project.model_with("yard.kasset", &Asked::default());
    assert_eq!(said(&right(made)), []);
    assert_eq!(files.placed, [real("base.placed.toml")]);
}

#[test]
fn a_detail_is_not_one_of_a_file() {
    let project = holding(
        "crate:make()",
        "\
[[placed]]
key = \"yard/stool_a1b2\"
model = \"./stool.glb\"
settings = { detail = \"light\" }

[[placed]]
key = \"yard/stool_c3d4\"
model = \"./stool.glb\"
",
    );
    project.write("stool.glb", STOOL);
    let made = yard(&project);
    let what = "stool_a1b2: there is no setting \"detail\": there is none";
    assert_eq!(
        said(&made),
        [(FindingKind::SettingUnmet, "yard.placed.toml:3", what)]
    );
    assert_eq!(made.placed.len(), 2);
    // The two stools are one source.
    let sources = made.made_of.sources.iter();
    assert_eq!(sources.filter(|it| it.file.is_some()).count(), 1);
}

#[test]
fn a_place_in_a_piece_put_by_hand_is_said_whatever_the_settings() {
    let project = project(
        "\
[[placed]]
key = \"yard/shed_a1b2\"
model = \"./crate.kasset\"

[[placed]]
key = \"yard/shed_a1b2/crate_c3d4\"
model = \"./crate.kasset\"

[[placed]]
key = \"yard/shed_a1b2/hook\"
at = [0, 0, 0]

[[placed]]
key = \"yard/crate_1/hook/crate_e5f6\"
model = \"./crate.kasset\"
",
    );
    let expected = [
        (
            FindingKind::NotPlaced,
            "yard.placed.toml:7",
            "\"shed_a1b2\" is a model that is placed: a piece is added beside it, or in its own places",
        ),
        (
            FindingKind::NotPlaced,
            "yard.placed.toml:11",
            "hook is in crate.kasset: open it to move it there",
        ),
        (
            FindingKind::NotPlaced,
            "yard.placed.toml:15",
            "\"crate_1\" is a model that is placed: a piece is added beside it, or in its own places",
        ),
    ];
    for asked in [Asked::default(), with_crates(2.0)] {
        let made = right(project.model_with("yard.kasset", &asked).0);
        assert_eq!(said(&made), expected);
        assert_eq!(made.placed.len(), 1);
    }
}

#[test]
fn a_setting_that_takes_the_key_of_a_piece_put_by_hand_leaves_it_out() {
    let project =
        project("[[placed]]\nkey = \"yard/crate_5\"\nmodel = \"./crate.kasset\"\nat = [0, 0, 3]\n");
    let made = yard(&project);
    assert_eq!((said(&made), made.placed.len()), (vec![], 1));
    // As the script writes it, it is an error: `a_text_that_cannot_be_put_on_is_an_error`.
    let made = right(project.model_with("yard.kasset", &with_crates(5.0)).0);
    let what = "with these settings, a part of yard.kasset has the key \"yard/crate_5\": this piece is left out, and needs another key";
    assert_eq!(
        said(&made),
        [(FindingKind::NotPlaced, "yard.placed.toml:3", what)]
    );
    assert_eq!(made.placed, []);
    let there = pivot(&made.reading.model, "yard/crate_5");
    assert_eq!(there, Vec3::new(5.0, 0.0, 0.0));
}

#[test]
fn a_piece_put_by_hand_has_its_variant_its_detail_and_its_identity() {
    let project = holding(
        "crate:make()",
        "\
[[placed]]
key = \"yard/crate_k7m2\"
model = \"./crate.kasset\"
variant = \"tall-2k4p\"
settings = { detail = \"light\" }
id = \"old_crate\"
",
    );
    let variant =
        "version = 1\nname = \"Tall\"\nmodel = \"crate.kasset\"\n\n[settings]\nhigh = 2\n";
    project.write("kassets/variants/tall-2k4p.toml", variant.as_bytes());
    let made = yard(&project);
    assert_eq!(said(&made), []);
    let (model, made_of) = (&made.reading.model, &made.made_of);
    let source = |path: &str| {
        let part = model.part_at(path).unwrap();
        &made_of.sources[made_of.parts[part].as_ref().unwrap()[0]]
    };
    let added = source("yard/crate_k7m2");
    assert_eq!(added.variant.as_deref(), Some("tall-2k4p"));
    assert_eq!(added.detail, Detail::Light);
    let other = source("yard/crate");
    assert_eq!(
        (other.variant.as_deref(), other.detail),
        (None, Detail::Fine)
    );
    assert_eq!(identities(&made)["yard/crate_k7m2"], "old_crate");
    // The hook is as high as the variant says.
    assert_eq!(pivot(model, "yard/crate_k7m2/hook").y, 2.0);
    assert_eq!(pivot(model, "yard/crate/hook").y, 1.0);
}

#[test]
fn a_piece_of_one_copy_of_a_group_is_moved_alone() {
    let project = project("[[placed]]\nkey = \"yard/row_2/a\"\nat = [3, 0, 0]\n");
    project.write(
        "yard.kasset",
        b"local crate = require('./crate.kasset')
return ka.model({ version = 1, placed = './yard.placed.toml', make = function()
	local row = ka.part('row', { crate:make():named('a') })
	return ka.part('yard', { row, row:move(0, 0, 4):named('row_2') })
end })",
    );
    let made = yard(&project);
    assert_eq!(said(&made), []);
    let model = &made.reading.model;
    assert_eq!(pivot(model, "yard/row/a"), Vec3::ZERO);
    assert_eq!(pivot(model, "yard/row_2/a"), Vec3::new(3.0, 0.0, 4.0));
    let mesh = |path: &str| model.parts[model.part_at(path).unwrap()].mesh;
    assert!(mesh("yard/row/a").is_some());
    assert_eq!(mesh("yard/row/a"), mesh("yard/row_2/a"));
}

#[test]
fn a_piece_in_a_mirrored_group_goes_by_the_group_before_its_mirror() {
    let project = holding(
        "ka.part('row', { crate:make():named('a') }):mirror('x'):move(10, 0, 0)",
        "[[placed]]\nkey = \"yard/row/a\"\nat = [2, 0, 1]\nturn = 90\n",
    );
    let model = yard(&project).reading.model;
    let there = pivot(&model, "yard/row/a");
    assert!(there.distance(Vec3::new(8.0, 0.0, 1.0)) < 1e-5, "{there}");
    // No part is mirrored itself: its shapes are, and it is turned the other way.
    let turned = model.parts[model.part_at("yard/row/a").unwrap()].world;
    let turned = turned.x_axis.truncate();
    assert!(turned.distance(Vec3::Z) < 1e-6, "{turned}");
}

#[test]
fn a_text_that_is_typed_stands_for_the_one_of_the_disk() {
    let model = |project: &Project, text: &str| {
        let script = project.script("yard.kasset").unwrap();
        let path = script.path().with_file_name("yard.placed.toml");
        let typed = Typed::default().with(&path, Arc::from(text));
        kassets_script::model(
            &script.with(typed),
            &Asked::default(),
            &project.limits,
            &Stop::default(),
            &mut Files::default(),
        )
    };
    let typed = text("[[placed]]\nkey = \"yard/crate_2\"\nat = [2, 0, 3]\n");
    let another = project("[[placed]]\nkey = \"yard/crate_2\"\ngone = true\n");
    // It may not be there yet.
    let none = Project::new(&[("yard.kasset", YARD), ("crate.kasset", CRATE)]);
    assert!(none.model("yard.kasset").is_err());
    for project in [&another, &none] {
        let made = right(model(project, &typed));
        let there = pivot(&made.reading.model, "yard/crate_2");
        assert_eq!(there, Vec3::new(2.0, 0.0, 3.0));
    }
    // It is not to be larger than one that is read.
    let error = model(&none, &" ".repeat(MOST_BYTES as usize + 1)).unwrap_err();
    assert!(
        error.what.contains("more than the 1,048,576 allowed"),
        "{error}"
    );
}

/// One triangle, whose only node is twice as large and out of its place.
const BOARD: &str = r#"{
"asset": { "version": "2.0" },
"scene": 0,
"scenes": [{ "nodes": [0] }],
"nodes": [{ "name": "board", "mesh": 0, "scale": [2, 2, 2], "translation": [5, 0, 0] }],
"meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 } }] }],
"accessors": [{ "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3", "min": [0, 0, 0], "max": [1, 1, 0] }],
"bufferViews": [{ "buffer": 0, "byteLength": 36 }],
"buffers": [{ "uri": "data:application/octet-stream;base64,AAAAAAAAAAAAAAAAAACAPwAAAAAAAAAAAAAAAAAAgD8AAAAA", "byteLength": 36 }]
}"#;

#[test]
fn a_file_whose_root_has_a_scale_keeps_it_where_a_hand_puts_it() {
    let project = holding(
        "ka.file('./board.gltf'):make()",
        "[[placed]]\nkey = \"yard/board\"\nat = [1, 0, 3]\nturn = 90\n",
    );
    project.write("board.gltf", BOARD.as_bytes());
    let made = yard(&project);
    assert_eq!(made.placed[0].given, Some([5.0, 0.0, 0.0]));
    let model = &made.reading.model;
    assert_eq!(pivot(model, "yard/board"), Vec3::new(1.0, 0.0, 3.0));
    let local = model.parts[model.part_at("yard/board").unwrap()].local;
    let across = local.x_axis.truncate();
    assert!(
        across.distance(Vec3::new(0.0, 0.0, -2.0)) < 1e-5,
        "{across}"
    );
}
