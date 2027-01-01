//! The model a script gives: its parts, its settings, its materials, and the errors of whoever writes
//! one. The scripts of `docs/scripts/` are read here as they are.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use common::{Project, assert_error, holding, made};
use kassets_core::changes::Tint;
use kassets_core::glam::{Mat4, Vec3};
use kassets_core::model::{Channel, Found, Material, Model, TextureSource, Transparency};
use kassets_core::report::FindingKind;
use kassets_core::solids::Detail;
use kassets_core::{Folder, Limits as ReadLimits, facts, glb, read_model};
use kassets_script::{Asked, Files, Given, Made, ScriptError, ScriptErrorKind, SettingKind};

fn root() -> PathBuf {
    Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../..")
}

/// The scripts of the documents, beside the textures of the demo.
fn demo() -> Project {
    let project = Project::new(&[]);
    for name in ["chair", "caster", "shelf"] {
        let script = root().join(format!("docs/scripts/{name}.kasset"));
        project.write(&format!("{name}.kasset"), &fs::read(script).unwrap());
    }
    project.copy_folder(&root().join("assets/demo/textures"), "textures");
    project
}

#[test]
fn the_scripts_of_the_demo_are_those_of_the_documents() {
    for name in ["chair.kasset", "caster.kasset"] {
        let read = |folder: &str| fs::read_to_string(root().join(folder).join(name)).unwrap();
        assert!(read("assets/demo") == read("docs/scripts"), "{name}");
    }
}

fn asked<const N: usize>(settings: [(&str, Given); N]) -> Asked {
    Asked {
        settings: settings
            .into_iter()
            .map(|(name, value)| (name.to_owned(), value))
            .collect(),
        ..Asked::default()
    }
}

fn paths(model: &Model) -> BTreeSet<String> {
    (0..model.parts.len())
        .map(|part| model.part_path(part))
        .collect()
}

fn read_names(made: &Made, is_read: bool) -> Vec<&str> {
    let settings = made.settings.iter().filter(|it| it.is_read == is_read);
    settings.map(|it| it.setting.name.as_str()).collect()
}

fn chair_with(asked: &Asked) -> Made {
    let (made, _) = demo().model_with("chair.kasset", asked);
    let made = made.unwrap_or_else(|error| panic!("{error}"));
    let model = &made.reading.model;
    println!(
        "{asked:?}: {} triangles, {:?}, {:?}",
        model.triangle_count(),
        model.bounds().unwrap().size(),
        made.took
    );
    made
}

#[test]
fn the_demo_chair_has_the_parts_of_its_glb() {
    let made = chair_with(&Asked::default());
    let folder = Folder::open(&root().join("assets/demo")).unwrap();
    let path = folder.root().join("chair.glb");
    let glb = read_model(&folder, &path, &ReadLimits::default()).unwrap();
    let model = &made.reading.model;
    assert_eq!(paths(model), paths(&glb.model));
    assert_eq!(made.reading.findings, []);

    // A change that was put on a part of the file finds the one of the script, with its materials.
    let materials = |model: &Model, path: &str| -> BTreeSet<String> {
        let part = &model.parts[model.part_at(path).unwrap()];
        let mesh = part.mesh.map(|mesh| &model.meshes[mesh].surfaces);
        let used = mesh.into_iter().flatten().filter_map(|it| it.material);
        used.map(|it| model.material_key(it)).collect()
    };
    for path in paths(model) {
        assert_eq!(
            materials(model, &path),
            materials(&glb.model, &path),
            "{path}"
        );
    }
    let (size, of_glb) = (model.bounds().unwrap(), glb.model.bounds().unwrap());
    assert!((size.size() - of_glb.size()).abs().max_element() < 0.01);
    assert!((size.min - of_glb.min).abs().max_element() < 0.01);

    // The casters are one mesh, as in a file.
    let mesh = |name: &str| model.parts[model.part_at(name).unwrap()].mesh;
    assert_eq!(mesh("chair/frame/caster_1"), mesh("chair/frame/caster_4"));

    let light = chair_with(&Asked {
        detail: Detail::Light,
        ..Asked::default()
    });
    assert_eq!(paths(&light.reading.model), paths(model));
    assert!(light.reading.model.triangle_count() * 2 < model.triangle_count());
}

#[test]
fn the_demo_chair_without_armrests_has_no_armrest() {
    let whole = chair_with(&Asked::default());
    let made = chair_with(&asked([("arms", Given::Switch(false))]));
    let mut wanted = paths(&whole.reading.model);
    assert!(wanted.remove("chair/frame/armrest_left"));
    assert!(wanted.remove("chair/frame/armrest_right"));
    assert_eq!(paths(&made.reading.model), wanted);
}

/// Whoever stands in front of the back sees its cushion, not the inside of what is behind it.
#[test]
fn the_back_of_the_chair_keeps_its_outside_at_its_widest() {
    for (width, height, detail) in [
        (0.50, 0.54, Detail::Fine),
        (0.70, 0.54, Detail::Fine),
        (0.70, 0.54, Detail::Light),
        (0.70, 0.34, Detail::Fine),
        (0.70, 0.76, Detail::Fine),
    ] {
        let settings = [
            ("width", Given::Number(width)),
            ("back_height", Given::Number(height)),
        ];
        let made = chair_with(&Asked {
            detail,
            ..asked(settings)
        });
        let model = &made.reading.model;
        let index = model.part_at("chair/frame/back").unwrap();
        let back = &model.parts[index];
        let surfaces = &model.meshes[back.mesh.unwrap()].surfaces;
        let bounds = model.part_bounds(index).unwrap();
        let middle = (bounds.min + bounds.max) / 2.0 - back.pivot();
        let size = bounds.size();
        for (across, up) in (-3..=3).flat_map(|x| (-3..=3).map(move |y| (x as f32, y as f32))) {
            // Straight to the back, beside the sides of the triangles.
            let x = middle.x + size.x * (0.1 * across + 0.0123);
            let y = middle.y + size.y * (0.1 * up + 0.0071);
            let met = surfaces.iter().flat_map(|surface| {
                surface.triangles.iter().filter_map(move |triangle| {
                    let [a, b, c] = triangle.map(|index| surface.positions[index as usize]);
                    let out = (b - a).cross(c - a);
                    let at = Vec3::new(x, y, 0.0);
                    let sides = [(a, b), (b, c), (c, a)].map(|(p, q)| (q - p).cross(at - p).z);
                    let is_met = sides.iter().all(|&side| side * out.z > 0.0);
                    let z = a.z - ((x - a.x) * out.x + (y - a.y) * out.y) / out.z;
                    let normal = surface.normals[triangle[0] as usize];
                    is_met.then_some((z, out.z, normal.z))
                })
            });
            let first = met.max_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
            assert!(
                first.1 > 0.0 && first.2 > 0.0,
                "{width} by {height}, {detail:?}: at {across} {up}, {first:?}"
            );
        }
    }
}

#[test]
fn the_demo_chair_on_four_legs() {
    let made = chair_with(&asked([("base", Given::Word("legs".into()))]));
    let model = &made.reading.model;
    let names = paths(model);
    for name in ["front_left", "front_right", "back_left", "back_right"] {
        assert!(names.contains(&format!("chair/frame/leg_{name}")), "{name}");
    }
    assert!(
        !names
            .iter()
            .any(|it| it.contains("caster") || it.contains("gas_lift"))
    );
    // It stands on them.
    let floor = model.bounds().unwrap().min.y;
    assert!(floor.abs() < 0.006, "{floor}");
}

#[test]
fn the_scripts_of_the_documents_run_at_their_limits() {
    let project = demo();
    for name in ["chair.kasset", "caster.kasset", "shelf.kasset"] {
        let written = project
            .model(name)
            .unwrap_or_else(|error| panic!("{error}"));
        for chosen in &written.settings {
            let values = match &chosen.setting.kind {
                SettingKind::Length { min, max }
                | SettingKind::Angle { min, max }
                | SettingKind::Number { min, max } => {
                    vec![Given::Number(*min), Given::Number(*max)]
                }
                SettingKind::Whole { min, max } => {
                    let limits = [min, max].into_iter().flatten();
                    limits.map(|limit| Given::Number(*limit)).collect()
                }
                SettingKind::Switch => vec![Given::Switch(true), Given::Switch(false)],
                SettingKind::Choice(all) => all.iter().cloned().map(Given::Word).collect(),
            };
            for value in values {
                for detail in [Detail::Fine, Detail::Light] {
                    let asked = Asked {
                        settings: BTreeMap::from([(chosen.setting.name.clone(), value.clone())]),
                        detail,
                        ..Asked::default()
                    };
                    let (made, _) = project.model_with(name, &asked);
                    let made = made.unwrap_or_else(|error| panic!("{asked:?}: {error}"));
                    assert_eq!(made.reading.findings, [], "{asked:?}");
                }
            }
        }
    }
}

/// Each says the line, what is wrong, and what may be right.
#[test]
fn a_wrong_name_proposes_the_right_one() {
    let setting = "settings = { ka.length('width', 1, { min = 0, max = 2 }) },";
    for (make, line, what) in [
        (
            "\nreturn s.widht",
            3,
            "there is no setting \"widht\": \"width\"?",
        ),
        ("return s.zzz", 2, "there are \"width\", \"detail\""),
        ("return ka.bxo(1, 1, 1)", 2, "ka has no \"bxo\": \"box\"?"),
        (
            "return ka.box(1, 1, 1, { ruond = 0.1 })",
            2,
            "ka.box has no option \"ruond\": \"round\"?",
        ),
        (
            "return ka.box(1, 1, 1):mvoe(1, 1, 1)",
            2,
            "a shape has no \"mvoe\": \"move\"?",
        ),
        (
            "return ka.box(1, 1, 1):named('a')",
            2,
            "a shape has no \"named\"",
        ),
        (
            "return ka.part('a', {}):paint(1)",
            2,
            "a part has no \"paint\"",
        ),
        (
            "return ka.skin({}, { open = 'strat' })",
            2,
            "\"open\" of ka.skin is \"strat\": \"start\"?",
        ),
        (
            "return ka.box(1, 1, 1):turn('w', 1)",
            2,
            "the axis of :turn is \"w\": \"x\"?",
        ),
        (
            "return ka.material('a', { texture = { colour = './a.png' } })",
            2,
            "\"texture\" of ka.material has no \"colour\": \"color\"?",
        ),
        (
            "return ka.material('a', { tint = 'red' })",
            2,
            "\"red\": a colour is written \"#8a5a3c\"",
        ),
        (
            "return ka.swept({ { 0, 0, 0 }, { 1, 0, 0 } }, {})",
            2,
            "ka.swept needs \"side\"",
        ),
        (
            "return ka.box(1, 1)",
            2,
            "the depth of ka.box is nothing: a number is asked for",
        ),
        (
            "return ka.box(1, 1, 1, 0.1)",
            2,
            "they go between { }, as { round = … }",
        ),
        (
            "return ka.box(1, 1, 1, {}, 1)",
            2,
            "ka.box takes only (width, height, depth, { … })",
        ),
        (
            "return ka.box(1, 0, 1)",
            2,
            "the height of ka.box is 0: from 0.00001",
        ),
        (
            "return ka.box(1, 1, 1, { round = 0.6 })",
            2,
            "ka.box: \"round\" is 0.6, and there is room for 0.5",
        ),
        (
            "return ka.turned({ { 1, 0 }, { 1 } })",
            2,
            "point 2 of the points of ka.turned has 1 numbers: { radius, height }",
        ),
        (
            "return ka.part('a', { ka.box(1, 1, 1), 1 })",
            2,
            "thing 2 of the part \"a\" is a number",
        ),
        (
            "return ka.part('a', ka.box(1, 1, 1))",
            2,
            "the things of ka.part is a shape",
        ),
        (
            "return ka.box(1, 1, 1).move(1, 2, 3)",
            2,
            "with \":\", as thing:move(…)",
        ),
        (
            "return { ka.box(1, 1, 1) }",
            1,
            "\"make\" gives back a list: one part is asked for",
        ),
        ("s.width = 1", 2, "never written"),
    ] {
        let script = format!(
            "return ka.model({{ version = 1, {setting} make = function(s)\n{make}\nend }})"
        );
        let project = Project::new(&[("main.kasset", &script)]);
        let error = project.model("main.kasset").unwrap_err();
        println!("{error}");
        assert_error(&error, ScriptErrorKind::Failed, Some(line), what);
    }
    // Those that whoever calls gives have no line.
    let script = format!(
        "return ka.model({{ version = 1, {setting} make = function(s) return ka.part('a', {{}}) end }})"
    );
    let project = Project::new(&[("main.kasset", &script)]);
    for (name, value, what) in [
        (
            "widht",
            Given::Number(1.0),
            "there is no setting \"widht\": \"width\"?",
        ),
        (
            "width",
            Given::Number(3.0),
            "the setting \"width\" is 3: from 0 to 2 metres",
        ),
        ("width", Given::Number(f64::NAN), "not a number"),
        (
            "width",
            Given::Switch(true),
            "the setting \"width\" is true: a number is asked for",
        ),
    ] {
        let (error, _) = project.model_with("main.kasset", &asked([(name, value)]));
        assert_error(&error.unwrap_err(), ScriptErrorKind::Refused, None, what);
    }
}

/// What ends the sentence of what this Kassets does not know, and is near nothing it knows.
const LATER: &str = ": it may be of a later Kassets, `ka update` installs it";

#[test]
fn an_unknown_function_far_from_any_says_ka_update() {
    for (make, what) in [
        ("return ka.trampoline(1)", "ka has no \"trampoline\""),
        (
            "return ka.box(1, 1, 1):trampoline()",
            "a shape has no \"trampoline\"",
        ),
        (
            "return ka.box(1, 1, 1, { springiness = 1 })",
            "ka.box has no option \"springiness\"",
        ),
    ] {
        let error = made(make).unwrap_err();
        let what = format!("{what}{LATER}");
        assert_error(&error, ScriptErrorKind::Failed, Some(2), &what);
    }
}

#[test]
fn a_near_name_still_proposes_it() {
    for (make, what) in [
        ("return ka.bxo(1, 1, 1)", "ka has no \"bxo\": \"box\"?"),
        (
            "return ka.box(1, 1, 1, { ruond = 0.1 })",
            "ka.box has no option \"ruond\": \"round\"?",
        ),
        // A name that is known, on another thing: those of this one are said.
        (
            "return ka.box(1, 1, 1):named('a')",
            "a shape has no \"named\": there are \"move\"",
        ),
        (
            "return ka.box(1, 1, 1, { sides = 3 })",
            "ka.box has no option \"sides\": there are",
        ),
    ] {
        let error = made(make).unwrap_err();
        assert_error(&error, ScriptErrorKind::Failed, Some(2), what);
        assert!(!error.what.contains("ka update"), "{error:?}");
    }
}

#[test]
fn a_later_version_of_ka_model_says_ka_update() {
    let script = "return ka.model({ version = 2, make = function(s) return ka.part('a', {}) end })";
    let error = Project::new(&[("main.kasset", script)])
        .model("main.kasset")
        .unwrap_err();
    let said = &error.what;
    assert!(
        said.contains("version 2") && said.ends_with(LATER),
        "{said}"
    );
}

#[test]
fn a_colour_of_no_choice_is_an_error() {
    for (colours, what) in [
        (
            "{ oka = '#b98f5d' }",
            "\"colours\" of ka.choice has \"oka\", which is no choice of \"wood\": \"oak\"?",
        ),
        (
            "{ '#b98f5d' }",
            "\"colours\" of ka.choice has 1, which is no choice of \"wood\"",
        ),
        (
            "{ oak = 'brown' }",
            "the colour of \"oak\" in ka.choice is \"brown\": a colour is written \"#8a5a3c\"",
        ),
        (
            "{ oak = true }",
            "the colour of \"oak\" in ka.choice is true: a colour is written \"#8a5a3c\"",
        ),
    ] {
        let script = format!(
            "return ka.model({{ version = 1, make = error, settings = {{\n\
             ka.choice('wood', 'oak', {{ 'oak', 'walnut' }}, {{ colours = {colours} }}) }} }})"
        );
        let error = Project::new(&[("main.kasset", &script)])
            .model("main.kasset")
            .unwrap_err();
        println!("{error}");
        assert_eq!(error.kind, ScriptErrorKind::Failed);
        assert!(
            error.line.is_some() && error.what.contains(what),
            "{what}: {error}"
        );
    }
}

#[test]
fn a_setting_says_what_is_wrong_with_it() {
    for (setting, what) in [
        (
            "ka.length('a', 3, { min = 0, max = 2 })",
            "is 3: from 0 to 2 metres, by its own limits",
        ),
        ("ka.length('a', 1)", "ka.length needs \"min\""),
        ("ka.angle('a', 1, { min = 3, max = 2 })", "goes from 3 to 2"),
        ("ka.whole('a', 1.5)", "a whole number is asked for"),
        ("ka.whole('a', 0, { min = 1 })", "is 0: 1 at least"),
        ("ka.switch('a', 1)", "true or false"),
        (
            "ka.choice('a', 'b', { 'c', 'd' })",
            "is \"b\": one of \"c\", \"d\" is asked for",
        ),
        ("ka.choice('a', 'b', { 'b', 'b' })", "twice"),
        ("ka.length('', 1, { min = 0, max = 2 })", "it is empty"),
        (
            "ka.length('back height', 1, { min = 0, max = 2 })",
            "only letters, digits",
        ),
        ("ka.switch('detail', true)", "always there"),
        (
            "ka.switch('a', true), ka.switch('a', true)",
            "two settings are called \"a\"",
        ),
        ("1", "thing 1 of \"settings\" of ka.model is a number"),
    ] {
        let script = format!(
            "return ka.model({{ version = 1, make = error, settings = {{\n{setting} }} }})"
        );
        let error = Project::new(&[("main.kasset", &script)])
            .model("main.kasset")
            .unwrap_err();
        println!("{error}");
        assert_eq!(error.kind, ScriptErrorKind::Failed);
        assert!(
            error.line.is_some() && error.what.contains(what),
            "{what}: {error}"
        );
    }
    for (script, what) in [
        ("return 1", "gives back a number, and no model"),
        ("local a = 1", "gives back nothing, and no model"),
        (
            "return ka.model({ version = 2, make = error })",
            "for the version 2",
        ),
        ("return ka.model({ make = error })", "needs \"version\""),
        ("return ka.model({ version = 1 })", "needs \"make\""),
    ] {
        let error = Project::new(&[("main.kasset", script)])
            .model("main.kasset")
            .unwrap_err();
        assert!(error.what.contains(what), "{what}: {error}");
    }
}

const LEG: &str = "return ka.model({
    version = 1,
    settings = { ka.length('high', 1, { min = 0.5, max = 2 }) },
    make = function(s)
        return ka.part('leg', { ka.turned({ { 0.1, 0 }, { 0.1, s.high } }), ka.point(s.detail) })
    end,
})";

#[test]
fn a_script_uses_another_with_its_settings() {
    let table = "local leg = require('./parts/leg.kasset')
        return ka.model({ version = 1, make = function(s)
            return ka.part('table', {
                leg:make(),
                leg:make({ high = 2 }):move(1, 0, 0),
                leg:make({ detail = 'light' }):named('light'),
            })
        end })";
    let project = Project::new(&[
        ("table.kasset", table),
        ("parts/leg.kasset", LEG),
        (
            "wrong.kasset",
            "return require('./parts/leg.kasset'):make({ hihg = 1 })",
        ),
        (
            "out.kasset",
            "\nreturn require('./parts/leg.kasset'):make({ high = 3 })",
        ),
        (
            "detail.kasset",
            "return require('./parts/leg.kasset'):make({ detail = 'low' })",
        ),
    ]);
    let (made, files) = project.model_with("table.kasset", &Asked::default());
    let made = made.unwrap();
    let model = &made.reading.model;
    let all: Vec<_> = (0..model.parts.len())
        .map(|it| model.part_path(it))
        .collect();
    // Two of one name are told apart as in a file. The detail is the one around, unless it is said.
    let wanted = [
        "table",
        "table/leg",
        "table/leg/fine",
        "table/leg#2",
        "table/leg#2/fine",
        "table/light",
        "table/light/light",
    ];
    assert_eq!(all, wanted);
    let height = |path: &str| {
        let bounds = model.part_bounds(model.part_at(path).unwrap()).unwrap();
        bounds.max.y
    };
    assert_eq!((height("table/leg"), height("table/leg#2")), (1.0, 2.0));
    let triangles = |path: &str| {
        let mesh = model.parts[model.part_at(path).unwrap()].mesh.unwrap();
        model.meshes[mesh].triangle_count()
    };
    assert!(triangles("table/light") < triangles("table/leg"));
    let real = |name: &str| project.folder().root().join(name);
    assert_eq!(
        files.scripts,
        [real("table.kasset"), real("parts/leg.kasset")]
    );

    let error = project.model("wrong.kasset").unwrap_err();
    assert_error(
        &error,
        ScriptErrorKind::Failed,
        Some(1),
        "\"hihg\": \"high\"?",
    );
    let error = project.model("out.kasset").unwrap_err();
    assert_error(
        &error,
        ScriptErrorKind::Failed,
        Some(2),
        "from 0.5 to 2 metres",
    );
    assert_eq!(error.file.to_str(), Some("out.kasset"));
    let error = project.model("detail.kasset").unwrap_err();
    assert_error(
        &error,
        ScriptErrorKind::Failed,
        Some(1),
        "\"fine\" or \"light\"",
    );
}

#[test]
fn a_script_that_asks_for_itself_is_an_error() {
    let project = Project::new(&[
        (
            "chair.kasset",
            "local a = 1\nlocal chair = require('./chair.kasset')\nreturn chair",
        ),
        ("a.kasset", "return require('./b.kasset')"),
        ("b.kasset", "\nreturn require('./a.kasset')"),
    ]);
    let error = project.model("chair.kasset").unwrap_err();
    assert_error(
        &error,
        ScriptErrorKind::Failed,
        Some(2),
        "chair.kasset asks for itself",
    );
    let error = project.model("a.kasset").unwrap_err();
    assert_error(
        &error,
        ScriptErrorKind::Failed,
        Some(2),
        "a.kasset asks for itself",
    );
    assert_eq!(error.file.to_str(), Some("b.kasset"));
    // A model that makes itself has no end either.
    let itself = "local me\nme = ka.model({ version = 1, make = function() return me:make() end })\nreturn me";
    let error = Project::new(&[("main.kasset", itself)])
        .model("main.kasset")
        .unwrap_err();
    assert_error(
        &error,
        ScriptErrorKind::Failed,
        Some(2),
        "one makes itself?",
    );
}

/// Run, or asked for by another, a `.kasset` that gives no model says it on its last line.
#[test]
fn a_kasset_that_gives_no_model_says_it() {
    let project = Project::new(&[
        ("kit.kasset", "local kit = {}\nreturn kit\n"),
        (
            "room.kasset",
            "local kit = require('./kit.kasset')\nreturn ka.model({})",
        ),
        ("kit.luau", "return {}"),
        (
            "helped.kasset",
            "return ka.model({ version = 1, make = require('./kit').make })",
        ),
    ]);
    let what = "the script gives back a list, and no model: it ends with return ka.model";
    for name in ["kit.kasset", "room.kasset"] {
        let error = project.model(name).unwrap_err();
        assert_error(&error, ScriptErrorKind::Failed, Some(2), what);
        assert_eq!(error.file.to_str(), Some("kit.kasset"), "{name}");
    }
    // A helper gives what it wants.
    let error = project.model("helped.kasset").unwrap_err();
    assert!(!error.what.contains("no model"), "{error}");
}

#[test]
fn a_require_without_its_extension_says_the_model_beside() {
    let project = Project::new(&[
        (
            "chair.kasset",
            "return ka.model({ version = 1, make = function() return ka.part('chair', { ka.box(1, 1, 1) }) end })",
        ),
        (
            "room.kasset",
            "\nlocal chair = require('./chair')\nreturn chair",
        ),
        (
            "hall.kasset",
            "local chair = require('./stool')\nreturn chair",
        ),
    ]);
    let error = project.model("room.kasset").unwrap_err();
    let what = "\"./chair.luau\": the file is not found, and a model is asked for with its \
        extension: require(\"./chair.kasset\")";
    assert_error(&error, ScriptErrorKind::Unreadable, Some(2), what);
    // Without a model beside, it is only not found.
    let error = project.model("hall.kasset").unwrap_err();
    assert_error(&error, ScriptErrorKind::Unreadable, Some(1), "not found");
    assert!(!error.what.contains(".kasset"), "{error}");
}

fn painted(texture: &str) -> String {
    format!(
        "local paint = ka.material('oak', {{ texture = {{ color = '{texture}' }}, pattern = 0.5 }})\n\
         return ka.model({{ version = 1, make = function()\n\
         return ka.part('a', {{ ka.box(1, 1, 1):paint(paint) }}) end }})"
    )
}

#[test]
fn a_path_out_of_the_project_is_refused() {
    let project = Project::new(&[
        ("furniture/inside.kasset", &painted("../woods/oak.png")),
        ("furniture/out.kasset", &painted("../../secret.png")),
        ("furniture/link.kasset", &painted("./linked.png")),
        ("furniture/through.kasset", &painted("./around/secret.png")),
        (
            "furniture/address.kasset",
            &painted("https://example.com/oak.png"),
        ),
        ("furniture/other.kasset", &painted("../notes.txt")),
        ("furniture/near.kasset", &painted("../woods/aok.png")),
        ("furniture/asks.kasset", "return require('../../secret')"),
        ("furniture/asks_link.kasset", "return require('./linked')"),
        ("woods/oak.png", "not read here"),
        ("notes.txt", "a"),
    ]);
    let around = project.around.path();
    fs::write(around.join("secret.png"), "secret").unwrap();
    fs::write(around.join("secret.luau"), "return 1").unwrap();
    let absolute = around.join("secret.png").display().to_string();
    project.write("furniture/absolute.kasset", painted(&absolute).as_bytes());
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let inside = around.join("project/furniture");
        symlink(around.join("secret.png"), inside.join("linked.png")).unwrap();
        symlink(around.join("secret.luau"), inside.join("linked.luau")).unwrap();
        symlink(around, inside.join("around")).unwrap();
    }

    // From the folder of the script, and by its real path.
    let (made, files) = project.model_with("furniture/inside.kasset", &Asked::default());
    let model = made.unwrap().reading.model;
    let oak = project.folder().root().join("woods/oak.png");
    assert_eq!(files.textures, std::slice::from_ref(&oak));
    let [texture] = model.textures.as_slice() else {
        panic!("{:?}", model.textures)
    };
    assert_eq!(texture.source, TextureSource::File(oak));
    assert_eq!(
        (texture.name.as_str(), texture.found),
        ("oak", Some(Found::Path))
    );

    for (name, what) in [
        ("out", "outside"),
        ("absolute", "outside"),
        ("link", "outside"),
        ("through", "outside"),
        ("asks", "outside"),
        ("asks_link", "outside"),
        ("address", "address"),
        ("other", ".png, .jpg, .jpeg or .tga"),
        ("near", "not found: \"oak.png\"?"),
    ] {
        let (error, files) =
            project.model_with(&format!("furniture/{name}.kasset"), &Asked::default());
        let error = error.unwrap_err();
        println!("{error}");
        assert_error(&error, ScriptErrorKind::Unreadable, Some(1), what);
        assert!(!error.what.contains(absolute.trim_end_matches(".png")) || name == "absolute");
        // Whoever watches knows what to wait for.
        let missing: Vec<_> = files
            .missing
            .iter()
            .map(|it| it.file_name().unwrap())
            .collect();
        // And a link that leads out may be put back by a file.
        let wanted: &[&str] = match name {
            "near" => &["aok.png"],
            "link" => &["linked.png"],
            "through" => &["secret.png"],
            "asks_link" => &["linked.luau"],
            _ => &[],
        };
        assert_eq!(missing, wanted, "{name}");
    }
}

/// A folder where a script is asked for may become the script: as one that is not found.
#[test]
fn a_folder_in_the_place_of_a_file_is_noted_as_not_there() {
    let project = Project::new(&[(
        "door.kasset",
        "local found = pcall(require, './swing')
        return ka.model({ version = 1, make = function()
            return ka.part('a', { ka.box(1, 1, 1) }) end })",
    )]);
    fs::create_dir(project.around.path().join("project/swing.luau")).unwrap();
    let (made, files) = project.model_with("door.kasset", &Asked::default());
    made.unwrap();
    assert_eq!(files.missing, [project.folder().root().join("swing.luau")]);
}

#[test]
fn two_materials_of_one_name_that_differ_are_an_error() {
    let project = Project::new(&[
        (
            "main.kasset",
            "local oak = ka.material('oak', { tint = '#cdb48a', roughness = 0.6 })
            local other = require('./other')
            return ka.model({ version = 1, make = function()
                return ka.part('a', { ka.box(1, 1, 1):paint(oak), ka.box(2, 1, 1):paint(other) })
            end })",
        ),
        (
            "other.luau",
            "\nreturn ka.material('oak', { tint = '#CDB48A', roughness = 0.6 })",
        ),
        (
            "wrong.kasset",
            "\nlocal oak = require('./other')\nreturn ka.material('oak', { tint = '#cdb48a' })",
        ),
    ]);
    // Said twice alike, they are one.
    let model = project.model("main.kasset").unwrap().reading.model;
    assert_eq!(model.materials.len(), 1);
    assert_eq!(model.meshes[0].surfaces.len(), 1);
    let error = project.model("wrong.kasset").unwrap_err();
    println!("{error}");
    assert_error(
        &error,
        ScriptErrorKind::Failed,
        Some(3),
        "other.luau:2: \"roughness\"",
    );
}

#[test]
fn the_settings_that_were_not_read_are_told() {
    let made = chair_with(&Asked::default());
    assert_eq!(read_names(&made, false), Vec::<&str>::new());
    let made = chair_with(&asked([
        ("arms", Given::Switch(false)),
        ("base", Given::Word("legs".into())),
    ]));
    assert_eq!(read_names(&made, false), ["arm_height", "feet", "wheel"]);
    // They come in the order of the script, with all it says of them.
    let names: Vec<_> = made
        .settings
        .iter()
        .map(|it| it.setting.name.as_str())
        .collect();
    let wanted = [
        "width",
        "depth",
        "height",
        "back_height",
        "lean",
        "arms",
        "arm_height",
        "base",
        "feet",
        "wheel",
    ];
    assert_eq!(names, wanted);
    let lean = &made.settings[4].setting;
    assert_eq!(
        lean.kind,
        SettingKind::Angle {
            min: 0.0,
            max: 22.0
        }
    );
    assert_eq!((lean.group.as_deref(), &lean.note), (Some("Back"), &None));
    let base = &made.settings[7];
    assert_eq!(base.setting.written, Given::Word("star".into()));
    assert_eq!(base.value, Given::Word("legs".into()));
}

#[test]
fn the_same_script_gives_the_same_model_twice() {
    let project = demo();
    let once = || {
        let (made, files) = project.model_with("chair.kasset", &Asked::default());
        let made = made.unwrap();
        let folder = project.folder();
        let facts = facts::Facts::of(Path::new("chair.kasset"), &made.reading, &folder).unwrap();
        (
            format!("{:?}", made.reading.model),
            format!("{facts:?}"),
            files,
        )
    };
    let first = once();
    assert!(first == once(), "the second one is another model");
    let Files {
        scripts,
        textures,
        variants,
        models,
        placed,
        project,
        missing,
        links,
        stamps: _,
    } = first.2;
    assert_eq!((scripts.len(), textures.len()), (2, 12));
    assert_eq!((variants.len(), models.len(), missing.len()), (0, 0, 0));
    assert!(links.is_empty());
    assert_eq!(placed, Vec::<PathBuf>::new());
    assert_eq!(project, None);
}

fn only(made: Result<Made, ScriptError>) -> Model {
    made.unwrap_or_else(|error| panic!("{error}")).reading.model
}

#[test]
fn a_part_is_where_it_was_put() {
    let model = only(made(
        "local leg = ka.part('leg', { ka.box(0.2, 1, 0.1):move(1, 0.5, 0) })
        return ka.part('table', { leg, leg:mirror('x'):named('other'), leg:turn('y', 90):move(0, 2, 0) })
            :move(0, 0, 3)",
    ));
    let near = |a: Vec3, b: [f32; 3]| (a - Vec3::from(b)).abs().max_element() < 1e-5;
    let bounds = |path: &str| model.part_bounds(model.part_at(path).unwrap()).unwrap();
    let leg = bounds("table/leg");
    assert!(near(leg.min, [0.9, 0.0, 2.95]) && near(leg.max, [1.1, 1.0, 3.05]));
    let other = bounds("table/other");
    assert!(near(other.min, [-1.1, 0.0, 2.95]) && near(other.max, [-0.9, 1.0, 3.05]));
    // Right goes to the back.
    let turned = bounds("table/leg#2");
    assert!(near(turned.min, [-0.05, 2.0, 1.9]) && near(turned.max, [0.05, 3.0, 2.1]));
    for part in &model.parts {
        // An object that is itself mirrored is turned inside out by many tools.
        assert!(!part.is_mirrored(), "{}", part.name);
        let above = part
            .parent
            .map_or(Mat4::IDENTITY, |it| model.parts[it].world);
        assert!((above * part.local).abs_diff_eq(part.world, 1e-5));
    }
    assert_eq!(model.parts[0].pivot(), Vec3::new(0.0, 0.0, 3.0));
    // Turned ones share the mesh, and the mirrored one has its own.
    let meshes: Vec<_> = model.parts.iter().map(|part| part.mesh).collect();
    assert_eq!(meshes, [None, Some(0), Some(1), Some(0)]);
}

/// Mirrored, in a part that is mirrored, and so on: what is seen never changes with who holds it.
#[test]
fn a_mirror_goes_through_the_parts() {
    let straight = "ka.turned({ { 0.1, 0 }, { 0.3, 0.5 }, { 0, 1 } }):move(1, 2, 3)";
    let shape = only(holding(&format!(
        "{straight}:mirror('z'):turn('x', 30):mirror('y')"
    )));
    let inside = |thing: &str| {
        only(holding(&format!(
            "ka.part('b', {{ ka.part('a', {{ {straight} }}):mirror('z') }}):turn('x', 30):mirror('y'){thing}"
        )))
    };
    let parts = inside("");
    let (one, other) = (shape.bounds().unwrap(), parts.bounds().unwrap());
    assert!((one.min - other.min).abs().max_element() < 1e-5);
    assert!((one.max - other.max).abs().max_element() < 1e-5);
    for model in [&shape, &parts, &inside(":mirror('x')")] {
        assert!(model.parts.iter().all(|part| !part.is_mirrored()));
        for part in model.parts.iter().filter(|part| part.mesh.is_some()) {
            for surface in &model.meshes[part.mesh.unwrap()].surfaces {
                for triangle in &surface.triangles {
                    let [a, b, c] = triangle.map(|it| surface.positions[it as usize]);
                    let out = (b - a).cross(c - a);
                    let normal = surface.normals[triangle[0] as usize];
                    assert!(out.length() < 1e-9 || out.dot(normal) > 0.0);
                    // The picture is not seen in a mirror either.
                    let [a, b, c] = triangle.map(|it| surface.uv_sets[0][it as usize]);
                    let turned = (b - a).perp_dot(c - a);
                    assert!(turned < 1e-6, "{turned}");
                }
            }
        }
    }
}

#[test]
fn a_material_is_what_it_says() {
    let project = Project::new(&[(
        "main.kasset",
        "local file = './wood.png'
        local all = {
            ka.material('plain'),
            ka.material('tinted', { tint = '#808080', roughness = 0.25, metallic = 1 }),
            ka.material('dressed', {
                texture = { color = file, occlusion_roughness_metallic = './packed.png', normal = './bumps.png' },
                pattern = 0.25,
            }),
            ka.material('metre', { texture = { color = file }, metallic = 0.5 }),
        }
        return ka.model({ version = 1, make = function()
            local things = { ka.box(1, 1, 1) }
            for _, material in all do table.insert(things, ka.box(1, 1, 1):paint(material)) end
            return ka.part('a', things)
        end })",
    )]);
    for name in ["wood", "packed", "bumps"] {
        project.write(&format!("{name}.png"), b"not read here");
    }
    let model = only(project.model("main.kasset"));
    // One without a material comes first, as it was written.
    let surfaces = model.meshes[0].surfaces.iter();
    let used: Vec<_> = surfaces.map(|surface| surface.material).collect();
    assert_eq!(used, [None, Some(0), Some(1), Some(2), Some(3)]);
    let [plain, tinted, dressed, metre] = model.materials.as_slice() else {
        panic!()
    };
    assert_eq!((plain.metallic, plain.roughness), (0.0, 0.7));
    assert!((tinted.base_color.x - 0.216).abs() < 0.001);
    assert_eq!((tinted.metallic, tinted.roughness), (1.0, 0.25));
    assert_eq!(dressed.base_color, Vec3::ONE);
    assert_eq!((dressed.metallic, dressed.roughness), (1.0, 1.0));
    let color = dressed.base_color_map.as_ref().unwrap();
    assert_eq!(color.uv_transform.matrix2.x_axis.x, 4.0);
    let channel = |map: &Option<kassets_core::model::Map>| {
        let map = map.as_ref().unwrap();
        (map.texture, map.channel)
    };
    assert_eq!(channel(&dressed.normal_map), (1, Channel::Rgb));
    assert_eq!(channel(&dressed.roughness_map), (2, Channel::Green));
    assert_eq!(channel(&dressed.metallic_map), (2, Channel::Blue));
    assert_eq!(channel(&dressed.occlusion_map), (2, Channel::Red));
    // One file is one texture, whoever wears it.
    assert_eq!(channel(&metre.base_color_map), (0, Channel::Rgb));
    assert_eq!(model.textures.len(), 3);
    assert_eq!(metre.metallic, 0.5);
    let color = metre.base_color_map.as_ref().unwrap();
    assert_eq!(color.uv_transform.matrix2.x_axis.x, 1.0);

    for (options, what) in [
        ("tint = '#808080'", "its \"tint\" already"),
        ("roughness = 1", "its \"roughness\" already"),
        ("metallic = 1", "its \"metallic\" already"),
    ] {
        let script = format!(
            "ka.material('a', {{ {options}, texture = {{ color = './wood.png', occlusion_roughness_metallic = './wood.png' }} }})"
        );
        let project = Project::new(&[("main.kasset", &script), ("wood.png", "")]);
        let error = project.model("main.kasset").unwrap_err();
        assert_error(&error, ScriptErrorKind::Failed, Some(1), what);
    }
}

/// A pane of glass whose material says these options, and the GLB it is written to.
fn glass(options: &str) -> (Model, Vec<u8>) {
    let script = format!(
        "local glass = ka.material('glass', {{ tint = '#9fb8b4'{options} }})
        return ka.model({{ version = 1, make = function()
            return ka.part('pane', {{ ka.box(1, 1, 0.01):paint(glass) }})
        end }})"
    );
    let project = Project::new(&[("main.kasset", &script)]);
    let model = only(project.model("main.kasset"));
    let path = project.folder().root().join("glass.glb");
    glb::write(&model, &path, &glb::Options::default()).unwrap();
    (model, fs::read(path).unwrap())
}

#[test]
fn an_opacity_of_one_is_opaque() {
    let (said, said_bytes) = glass(", opacity = 1");
    let (plain, plain_bytes) = glass("");
    assert_eq!(said.materials, plain.materials);
    assert_eq!(said.materials[0].transparency, Transparency::Opaque);
    assert_eq!(said.material_key(0), plain.material_key(0));
    assert!(said_bytes == plain_bytes);
    // So one that says it and one that does not are the same material.
    holding(
        "ka.box(1, 1, 1):paint(ka.material('glass', { opacity = 1 })),
        ka.box(1, 1, 1):paint(ka.material('glass'))",
    )
    .unwrap();

    // Nothing at all may be seen of it.
    let (clear, _) = glass(", opacity = 0");
    assert_eq!(clear.materials[0].transparency, Transparency::Blend);
    assert_eq!(clear.materials[0].opacity, 0.0);
}

/// The error of a script whose first line makes a material of these options, beside `wood.png`.
fn refused(options: &str) -> ScriptError {
    let script = format!("ka.material('a', {{ {options} }})");
    let project = Project::new(&[("main.kasset", &script), ("wood.png", "")]);
    project.model("main.kasset").unwrap_err()
}

#[test]
fn opacity_and_cutout_together_are_refused() {
    let error = refused("texture = { color = './wood.png' }, opacity = 0.5, cutout = 0.5");
    let what = "the material \"a\" has \"opacity\" and \"cutout\"";
    assert_error(&error, ScriptErrorKind::Failed, Some(1), what);

    // Each is a number, within its limits, as the others.
    for (options, what) in [
        (
            "opacity = 2",
            "\"opacity\" of ka.material is 2: from 0 to 1",
        ),
        ("opacity = 'half'", "a number is asked for"),
        (
            "texture = { color = './wood.png' }, cutout = 1.5",
            "\"cutout\" of ka.material is 1.5: from 0 to 1",
        ),
        (
            "texture = { color = './wood.png' }, cutout = 0",
            "\"cutout\" of ka.material is 0: it would cut nothing",
        ),
    ] {
        assert_error(&refused(options), ScriptErrorKind::Failed, Some(1), what);
    }
    // Two materials of one name that say another opacity.
    let error = made(
        "local a = ka.material('glass', { opacity = 0.3 })
        local b = ka.material('glass', { opacity = 0.4 })
        return ka.part('a', { ka.box(1, 1, 1):paint(a) })",
    )
    .unwrap_err();
    let what = "\"opacity\" is not the same";
    assert_error(&error, ScriptErrorKind::Failed, Some(3), what);
}

#[test]
fn a_cutout_without_a_picture_is_refused() {
    for options in [
        "tint = '#808080', cutout = 0.5",
        "texture = { normal = './wood.png' }, cutout = 0.5",
    ] {
        let what = "the material \"a\" has \"cutout\" and no picture \"color\"";
        assert_error(&refused(options), ScriptErrorKind::Failed, Some(1), what);
    }
}

#[test]
fn a_strength_without_a_glow_is_refused() {
    // Even the one that says nothing: the light it is the strength of is not there.
    for options in [
        "strength = 2",
        "strength = 1",
        "tint = '#808080', strength = 0.5",
    ] {
        let what = "the material \"a\" has \"strength\" and no \"glow\"";
        assert_error(&refused(options), ScriptErrorKind::Failed, Some(1), what);
    }

    // Each is within its limits, as the others, and says what it is.
    for (options, what) in [
        (
            "glow = '#ff9a20', strength = 1001",
            "\"strength\" of ka.material is 1001: from 0 to 1000",
        ),
        (
            "glow = '#ff9a20', strength = -1",
            "\"strength\" of ka.material is -1: from 0 to 1000",
        ),
        (
            "glow = '#ff9a20', strength = 'high'",
            "a number is asked for",
        ),
        (
            "glow = 'orange'",
            "\"glow\" of ka.material is \"orange\": a colour is written \"#ff9a20\"",
        ),
    ] {
        assert_error(&refused(options), ScriptErrorKind::Failed, Some(1), what);
    }

    // Two materials of one name that give off another light.
    for (a, b, what) in [
        (
            "glow = '#ff9a20'",
            "glow = '#ff9a21'",
            "\"glow\" is not the same",
        ),
        (
            "glow = '#ff9a20', strength = 2",
            "glow = '#ff9a20', strength = 3",
            "\"strength\" is not the same",
        ),
    ] {
        let error = made(&format!(
            "local a = ka.material('lamp', {{ {a} }})
            local b = ka.material('lamp', {{ {b} }})
            return ka.part('a', {{ ka.box(1, 1, 1):paint(a) }})"
        ))
        .unwrap_err();
        assert_error(&error, ScriptErrorKind::Failed, Some(3), what);
    }
}

/// A box whose material says these options, and the GLB it is written to.
fn lamp(options: &str) -> (Model, Vec<u8>) {
    let script = format!(
        "local lamp = ka.material('lamp', {{ tint = '#402000'{options} }})
        return ka.model({{ version = 1, make = function()
            return ka.part('lamp', {{ ka.box(1, 1, 1):paint(lamp) }})
        end }})"
    );
    let project = Project::new(&[("main.kasset", &script)]);
    let model = only(project.model("main.kasset"));
    let path = project.folder().root().join("lamp.glb");
    glb::write(&model, &path, &glb::Options::default()).unwrap();
    (model, fs::read(path).unwrap())
}

#[test]
fn a_material_without_glow_is_the_same_as_before() {
    let (plain, bytes) = lamp("");
    // Nothing of a light is in the material, nor in its file: the bytes are those of a model made
    // before there was a word for it.
    let wanted = Material {
        name: "lamp".into(),
        base_color: Tint([0x40, 0x20, 0x00]).linear(),
        ..Material::default()
    };
    assert_eq!(plain.materials, [wanted]);
    let text = String::from_utf8_lossy(&bytes);
    assert!(
        !text.contains("emissive") && !text.contains("Emissive"),
        "{text}"
    );

    // A strength of 1 is the one that is there without it: one material, and the same bytes.
    let (said, said_bytes) = lamp(", glow = '#ff9a20', strength = 1");
    let (glowing, glowing_bytes) = lamp(", glow = '#ff9a20'");
    assert_eq!(said.materials, glowing.materials);
    assert_eq!(said.material_key(0), glowing.material_key(0));
    assert!(said_bytes == glowing_bytes);
    holding(
        "ka.box(1, 1, 1):paint(ka.material('lamp', { glow = '#ff9a20', strength = 1 })),
        ka.box(1, 1, 1):paint(ka.material('lamp', { glow = '#ff9a20' }))",
    )
    .unwrap();
    // And it is not the one that gives off nothing.
    assert_ne!(said.materials, plain.materials);
    assert!(said_bytes != bytes);
}

/// A picture that Git LFS did not bring is said, and the model is shown: as for a file.
#[test]
fn a_texture_that_was_not_downloaded_is_a_finding() {
    let pointer = "version https://git-lfs.github.com/spec/v1\noid sha256:0\nsize 12\n";
    let project = Project::new(&[("main.kasset", &painted("./oak.png")), ("oak.png", pointer)]);
    let made = project.model("main.kasset").unwrap();
    assert_eq!(made.reading.findings.len(), 1);
    assert!(made.reading.findings[0].is_not_downloaded());
}

/// Rings of `{ radius, height }` around Y, and a skin over them with these options, then what is
/// written after it. `ka.skin` is on line 6.
fn skin_over(rings: &str, options: &str, then: &str) -> String {
    format!(
        "local rings = {{}}
        for _, at in {{ {rings} }} do
            table.insert(rings, ka.ring(2 * at[1], 2 * at[1], at[2], {{ sides = 24 }}))
        end
        return ka.part('skin', {{ ka.skin(rings, {{ {options} }}){then} }})"
    )
}

/// A rim that rolls in and goes back out under itself, through the flat piece that closes its end.
const ROLLED: &str =
    "{ 1, 0.5 }, { 0.9, 0.52 }, { 0.7, 0.48 }, { 0.65, 0.45 }, { 0.7, 0.42 }, { 0.96, 0.43 }";
const DOME: &str = "{ 1, 0 }, { 0.9, 0.3 }, { 0.6, 0.6 }, { 0.2, 0.75 }";

/// Each triangle of the model by its corners, and which way it looks, as long as its area.
fn faces(made: Result<Made, ScriptError>) -> BTreeMap<[[u32; 3]; 3], Vec3> {
    let model = only(made);
    let mut faces = BTreeMap::new();
    for mesh in &model.meshes {
        for surface in &mesh.surfaces {
            for triangle in &surface.triangles {
                let [a, b, c] = triangle.map(|it| surface.positions[it as usize]);
                let out = (b - a).cross(c - a);
                // Its normals go with it.
                let normal = surface.normals[triangle[0] as usize];
                assert!(out.length() < 1e-9 || out.dot(normal) > 0.0);
                let mut corners = [a, b, c].map(|it| it.to_array().map(f32::to_bits));
                corners.sort_unstable();
                faces.insert(corners, out);
            }
        }
    }
    faces
}

#[test]
fn a_rolled_rim_says_that_its_side_is_not_sure() {
    let rolled = made(&skin_over(ROLLED, "open = 'both'", "")).unwrap();
    let findings = &rolled.reading.findings;
    let said: Vec<_> = findings.iter().map(|it| (it.kind, &*it.place)).collect();
    assert_eq!(said, [(FindingKind::SideNotSure, "main.kasset:6")]);
    let what = &findings[0].what;
    assert!(what.contains("flip = true or flip = false"), "{what}");

    // Once it is said, true or false, nothing more is.
    for flip in ["true", "false"] {
        let options = format!("open = 'both', flip = {flip}");
        let made = made(&skin_over(ROLLED, &options, "")).unwrap();
        assert_eq!(made.reading.findings, [], "{flip}");
    }
    // The same rim that starts at another place, and ends just above the first ring, is right.
    let other =
        "{ 0.7, 0.42 }, { 0.96, 0.43 }, { 1, 0.5 }, { 0.9, 0.52 }, { 0.7, 0.48 }, { 0.65, 0.45 }";
    let made = made(&skin_over(other, "open = 'both'", "")).unwrap();
    assert_eq!(made.reading.findings, []);
}

/// What is said holds after what is done to the shape.
#[test]
fn the_other_side_is_taken_when_it_is_said() {
    for then in [
        "",
        ":warp(function(x, y, z) return x, y + 0.2 * x * x, z end)",
        ":mirror('x')",
        ":warp(function(x, y, z) return -x, y, z end)",
        ":cut({ 0, 0.47, 0 }, { 0, 1, 0 })",
    ] {
        for (rings, open) in [(ROLLED, "'both'"), (DOME, "'start'")] {
            let shape = |flip: &str| {
                let options = format!("open = {open}{flip}");
                faces(made(&skin_over(rings, &options, then)))
            };
            let (found, flipped) = (shape(""), shape(", flip = true"));
            assert_eq!(shape(", flip = false"), found, "{rings} {then}");
            assert_eq!(flipped.len(), found.len(), "{rings} {then}");
            for (corners, out) in &found {
                let other = flipped[corners];
                let error = (other + *out).length();
                assert!(
                    error <= 1e-4 * out.length(),
                    "{rings} {then}: {out} {other}"
                );
            }
        }
    }
}

/// None of them goes through the flat piece that closes it.
#[test]
fn a_dome_and_a_tube_say_nothing() {
    let tube = "{ 0.5, 0 }, { 0.5, 0.5 }, { 0.5, 1 }";
    let bell = "{ 0.2, 1 }, { 0.3, 0.7 }, { 0.6, 0.2 }, { 0.8, 0 }";
    // Its rim rolls in, and ends above the skin under it.
    let bowl = "{ 0.3, 0 }, { 0.8, 0.4 }, { 1, 0.5 }, { 0.97, 0.53 }, { 0.9, 0.5 }";
    for (rings, open) in [
        (DOME, "'start'"),
        (tube, "'both'"),
        (bell, "'end'"),
        (bowl, "'end'"),
    ] {
        let made = made(&skin_over(rings, &format!("open = {open}"), ""));
        let made = made.unwrap_or_else(|error| panic!("{rings}: {error}"));
        assert_eq!(made.reading.findings, [], "{rings}");
    }
}

#[test]
fn the_side_of_a_closed_skin_is_not_asked() {
    for flip in ["true", "false"] {
        let error = made(&skin_over(DOME, &format!("flip = {flip}"), "")).unwrap_err();
        let what = "ka.skin: \"flip\" is only for a skin that is left open";
        assert_error(&error, ScriptErrorKind::Failed, Some(6), what);
    }
}
