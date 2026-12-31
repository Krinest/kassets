//! The places that a hand gives to the pieces of a model, in a text that its script asks for.

mod common;

use std::collections::BTreeMap;

use kassets_core::Model;
use kassets_core::changes::Given;
use kassets_core::glam::Vec3;
use kassets_core::report::FindingKind;
use kassets_script::{Asked, Files, Instead, Made, ScriptError, ScriptErrorKind};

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
fn a_model_without_the_line_is_the_one_of_before() {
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
    let what = "yard.placed.toml:3: \"./crat.kasset\": the file is not found: \"crate.kasset\"?";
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
fn a_text_is_read_as_far_as_a_script_reads() {
    let project = project("");
    let outside = project.around.path().join("out.placed.toml");
    std::fs::write(outside, "version = 1\n").unwrap();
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
fn yards_that_place_yards_without_end_are_refused() {
    let project = Project::new(&[]);
    for at in 0..150 {
        let yard = format!(
            "return ka.model({{ version = 1, placed = './{at}.placed.toml', make = function()
	return ka.part('yard', {{}})
end }})"
        );
        let next = at + 1;
        let table = format!("[[placed]]\nkey = \"yard/next\"\nmodel = \"./{next}.kasset\"\n");
        project.write(&format!("{at}.kasset"), yard.as_bytes());
        project.write(&format!("{at}.placed.toml"), text(&table).as_bytes());
    }
    let error = project.model("0.kasset").unwrap_err();
    assert_eq!(error.kind, ScriptErrorKind::Failed, "{error}");
}
