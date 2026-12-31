//! `ka limits`, and what `ka validate` says of the models that go over one, through the real binary.

// No model of the demo is of use here.
#[allow(dead_code)]
mod common;

use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;

use serde_json::{Value, json};
use tempfile::TempDir;

use common::{TRIANGLE, document, gltf, run, text};

fn folder(files: &[(&str, &str)]) -> TempDir {
    let folder = TempDir::new().unwrap();
    for (name, content) in files {
        let path = folder.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    folder
}

/// A model 1 m wide, 1 m high and 0.5 m deep: two parts of two triangles, two materials, and two
/// pictures of 8 and 16 pixels.
fn stool() -> String {
    let nodes = json!([
        {"name": "seat", "mesh": 0, "children": [1]},
        {"name": "leg left", "mesh": 0, "translation": [0.0, 0.0, 0.5]},
    ]);
    let material = |at: usize| {
        json!({
            "name": format!("wood {at}"),
            "pbrMetallicRoughness": {"baseColorTexture": {"index": at}},
        })
    };
    let more = json!({
        "meshes": [{"primitives": [
            {"attributes": {"POSITION": 0}, "material": 0},
            {"attributes": {"POSITION": 0}, "material": 1},
        ]}],
        "materials": [material(0), material(1)],
        "textures": [{"source": 0}, {"source": 1}],
        "images": [{"uri": "small.png"}, {"uri": "wide.png"}],
    });
    gltf(nodes, more)
}

fn paint(path: &Path, width: u32, height: u32) {
    let file = fs::File::create(path).unwrap();
    let mut picture = png::Encoder::new(file, width, height);
    picture.set_color(png::ColorType::Rgb);
    let mut picture = picture.write_header().unwrap();
    let pixels = vec![120; (width * height * 3) as usize];
    picture.write_image_data(&pixels).unwrap();
}

/// A script that gives a seat as wide as its first setting, and a part for each leg and each board.
const SCRIPT: &str = "return ka.model({ version = 1, settings = {\n\
    ka.length('width', 0.5, { min = 0.4, max = 0.7 }),\n\
    ka.whole('legs', 3, { min = 3, max = 6 }),\n\
    ka.whole('boards', 1, { min = 1, max = 9 }),\n\
    }, make = function(s)\n\
    local things = { ka.part('seat', { ka.box(s.width, 0.1, 0.4) }) }\n\
    for at = 1, s.legs do\n\
    table.insert(things, ka.part('leg_' .. at, { ka.box(0.1, 0.4, 0.1) }))\n\
    end\n\
    for at = 1, s.boards do\n\
    table.insert(things, ka.part('board_' .. at, { ka.box(0.1, 0.1, 0.1) }))\n\
    end\n\
    return ka.part('stool', things)\n\
    end })\n";

fn limit(folder: &TempDir, text: &str) {
    fs::write(folder.path().join("kassets.toml"), text).unwrap();
}

fn kept(folder: &TempDir) -> String {
    fs::read_to_string(folder.path().join("kassets.toml")).unwrap()
}

/// What the command says, once it did what was asked.
#[track_caller]
fn said(from: &Path, args: &[&str]) -> String {
    let output = run(from, args);
    assert_eq!(output.stderr, b"", "{args:?}: {}", text(&output.stderr));
    assert_eq!(output.status.code(), Some(0), "{args:?}");
    text(&output.stdout)
}

/// What `ka validate` finds, and its code.
#[track_caller]
fn validated(from: &Path, args: &[&str], code: i32) -> Value {
    let output = run(from, &[&["validate", "--json"][..], args].concat());
    let said = text(&output.stderr);
    assert_eq!(output.status.code(), Some(code), "{args:?}: {said}");
    document(&output)
}

/// The limits that a model goes over.
fn over(model: &Value) -> Vec<&Value> {
    let findings = model["findings"].as_array().unwrap().iter();
    findings.filter(|f| f["kind"] == "over_limit").collect()
}

#[test]
fn without_a_limit_nothing_is_judged() {
    let folder = folder(&[("My Stool.gltf", &stool()), ("script.kasset", SCRIPT)]);
    let from = folder.path();
    assert_eq!(said(from, &["limits"]), "no limit is set\n");
    for text in ["", "[limits]\n", "[scale]\n\"My Stool.gltf\" = 100\n"] {
        limit(&folder, text);
        assert_eq!(said(from, &["limits"]), "no limit is set\n");
        let found = validated(from, &[".", "--trust"], 0);
        assert_eq!(found["counts"]["models"], 2);
        assert_eq!(found["counts"]["errors"], 0);
        assert_eq!(found["not_judged"], Value::Null);
        for model in found["models"].as_array().unwrap() {
            assert!(over(model).is_empty(), "{text}: {model:#}");
        }
    }
}

#[test]
fn a_model_over_a_limit_is_an_error() {
    let folder = folder(&[("stool.gltf", &stool())]);
    let from = folder.path();
    paint(&from.join("small.png"), 8, 4);
    paint(&from.join("wide.png"), 16, 4);
    let on_card = &validated(from, &["."], 0)["models"][0]["memory_bytes"];
    let on_card = ["shapes", "textures"].map(|of| on_card[of].as_u64().unwrap());
    let on_card = on_card.iter().sum::<u64>() as f64 / 1e6;

    let kinds = [
        ("triangles", "3", "4", json!(4), "4 triangles, 3 at most"),
        ("parts", "1", "2", json!(2), "2 parts, 1 at most"),
        ("materials", "1", "2", json!(2), "2 materials, 1 at most"),
        ("textures", "1", "2", json!(2), "2 textures, 1 at most"),
        (
            "texture_size",
            "15",
            "16",
            json!(16),
            "the texture \"wide.png\" is 16 pixels on its longest side, 15 pixels at most",
        ),
        (
            "memory_mb",
            "0.0001",
            "1",
            json!(on_card),
            "MB on the card, 0.0001 MB at most",
        ),
        (
            "width",
            "[0, 0.9]",
            "[0, 1]",
            json!(1.0),
            "1 m wide, 0 to 0.9 m",
        ),
        (
            "depth",
            "[0.6, 2.5]",
            "[0.5, 0.5]",
            json!(0.5),
            "0.5 m deep, 0.6 to 2.5 m",
        ),
        (
            "height",
            "[0.2, 0.75]",
            "[0.2, 1.0]",
            json!(1.0),
            "1 m high, 0.2 to 0.75 m",
        ),
        // Its two parts are two triangles, one half a metre behind the other.
        (
            "apart",
            "0.002",
            "0.5",
            json!(0.5),
            "a piece of the part \"seat/leg left\" is 500 mm away from the part \"seat\", 2 mm at \
             most",
        ),
    ];
    for (name, wrong, right, has, message) in kinds {
        limit(&folder, &format!("# mine\n[limits]\n{name} = {wrong}\n"));
        let found = validated(from, &["."], 1);
        assert_eq!(found["counts"]["errors"], 1, "{name}");
        let model = &found["models"][0];
        assert_eq!(model["error"], Value::Null, "{name}");
        let all = over(model);
        assert_eq!(all.len(), 1, "{name}: {model:#}");
        let finding = all[0];
        assert_eq!(finding["place"], "kassets.toml:3", "{name}");
        let words = finding["message"].as_str().unwrap();
        assert!(words.ends_with(message), "{name}: {words}");
        assert_eq!(finding["limit"]["name"], name);
        assert_eq!(finding["limit"]["category"], Value::Null, "{name}");
        assert_eq!(finding["limit"]["line"], 3, "{name}");
        assert_eq!(finding["limit"]["has"], has, "{name}");
        // What makes it wrong comes before its warnings.
        assert_eq!(&model["findings"][0], finding, "{name}");

        let output = run(from, &["validate", "stool.gltf"]);
        assert_eq!(output.status.code(), Some(1), "{name}");
        let report = text(&output.stdout);
        // The triangle has no normals, which is a warning: the line says which it is.
        let start = "error: stool.gltf\n  error: kassets.toml:3: ";
        assert!(report.starts_with(start), "{name}: {report}");
        assert!(report.contains(message), "{name}: {report}");
        let output = run(from, &["validate", ".", "--json"]);
        let lines = text(&output.stderr);
        let start = "error: ./stool.gltf: kassets.toml:3: ";
        assert!(lines.starts_with(start), "{name}: {lines}");

        // As much as is allowed is right.
        limit(&folder, &format!("[limits]\n{name} = {right}\n"));
        let found = validated(from, &["."], 0);
        assert!(over(&found["models"][0]).is_empty(), "{name}: {found:#}");
    }

    // The file and the parts have a finding each.
    limit(&folder, "[limits]\nnames = \"snake_case\"\n");
    let found = validated(from, &["."], 1);
    let all = over(&found["models"][0]);
    assert_eq!(all.len(), 1, "{found:#}");
    assert_eq!(all[0]["object"], "seat/leg left");
    assert_eq!(all[0]["count"], 1);
    assert_eq!(all[0]["limit"]["value"], "snake_case");
    assert_eq!(all[0]["limit"]["has"], "leg left");
    let words = "the name of the part, \"leg left\", is not in snake_case";
    assert_eq!(all[0]["message"], words);
    limit(&folder, "[limits]\nnames = \"PascalCase\"\n");
    let found = validated(from, &["."], 1);
    let all = over(&found["models"][0]);
    let has: Vec<_> = all.iter().map(|it| &it["limit"]["has"]).collect();
    assert_eq!(has, ["stool", "seat"]);
    assert_eq!(all[0]["object"], Value::Null);
    assert_eq!(
        (&all[1]["object"], &all[1]["count"]),
        (&json!("seat"), &json!(2))
    );

    // The corrected size is the one that is judged.
    let height = "[limits]\nheight = [0.2, 1.0]\n\n[scale]\n\"stool.gltf\" = 2\n";
    limit(&folder, height);
    let found = validated(from, &["stool.gltf"], 1);
    let all = over(&found["models"][0]);
    assert_eq!(all[0]["message"], "2 m high, 0.2 to 1 m");
}

#[test]
fn a_limit_of_unique_triangles_is_judged() {
    // Its two parts show one mesh of two triangles.
    let folder = folder(&[("stool.gltf", &stool())]);
    let from = folder.path();
    limit(&folder, "[limits]\nunique_triangles = 1\n");
    let found = validated(from, &["."], 1);
    let all = over(&found["models"][0]);
    assert_eq!(all.len(), 1, "{found:#}");
    assert_eq!(all[0]["message"], "2 unique triangles, 1 at most");
    let line = json!({
        "name": "unique_triangles", "category": null, "line": 2, "value": 1, "has": 2,
    });
    assert_eq!(all[0]["limit"], line);

    // As much as is allowed is right, however many are drawn.
    limit(&folder, "[limits]\nunique_triangles = 2\n");
    let found = validated(from, &["."], 0);
    assert!(over(&found["models"][0]).is_empty(), "{found:#}");

    assert_eq!(
        said(from, &["limits", "set", "unique_triangles", "2000"]),
        "unique_triangles: 2,000 at most\nwritten: kassets.toml\n"
    );
    assert_eq!(kept(&folder), "[limits]\nunique_triangles = 2000\n");
    let listed = said(from, &["limits"]);
    assert_eq!(listed, "unique_triangles  2,000 at most\n");
    let output = run(from, &["limits", "set", "unique_triangles", "1.5"]);
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn a_limit_of_triangles_judges_as_before() {
    let folder = folder(&[("stool.gltf", &stool())]);
    let from = folder.path();
    // Two are held, and four are drawn: these are judged.
    limit(&folder, "[limits]\ntriangles = 3\n");
    let found = validated(from, &["."], 1);
    let all = over(&found["models"][0]);
    assert_eq!(all.len(), 1, "{found:#}");
    assert_eq!(all[0]["message"], "4 triangles, 3 at most");
    assert_eq!(all[0]["limit"]["has"], 4);
    limit(&folder, "[limits]\ntriangles = 4\n");
    let found = validated(from, &["."], 0);
    assert!(over(&found["models"][0]).is_empty(), "{found:#}");
}

#[test]
fn the_limit_of_a_category_wins() {
    let stool = stool();
    let folder = folder(&[
        ("office_seats/stool.gltf", &stool),
        ("lamps/lamp.gltf", &stool),
    ]);
    let from = folder.path();
    let limits = "[limits]\nparts = 1\nmaterials = 1\n\n\
                  [limits.categories.\"Office S\u{e9}ats\"]\nparts = 2\n";
    limit(&folder, limits);
    let names = |found: &Value, model: usize| -> Vec<String> {
        let all = over(&found["models"][model]).into_iter();
        all.map(|it| it["message"].as_str().unwrap().to_owned())
            .collect()
    };
    // By path: the lamp first.
    let found = validated(from, &["."], 1);
    let materials = "2 materials, 1 at most";
    assert_eq!(names(&found, 0), ["2 parts, 1 at most", materials]);
    // Its own line for the parts, and that of the project for the rest.
    assert_eq!(names(&found, 1), [materials]);

    // A tighter one, for a model that a rule put there. The same from any folder, and alone.
    let filed = "[categories]\n\"lamps/lamp.gltf\" = \"office-seats\"\n";
    let limits = "[limits]\nparts = 9\n\n[limits.categories.\"Office seats\"]\nparts = 1\n";
    limit(&folder, &format!("{limits}\n{filed}"));
    let words = "2 parts, 1 at most for Office seats";
    let found = validated(from, &["."], 1);
    assert_eq!(names(&found, 0), [words]);
    assert_eq!(names(&found, 1), [words]);
    let line = &over(&found["models"][0])[0]["limit"];
    let expected = json!({
        "name": "parts", "category": "Office seats", "line": 5, "value": 1, "has": 2,
    });
    assert_eq!(*line, expected);
    for (from, args) in [
        (from.to_owned(), ["lamps"]),
        (from.to_owned(), ["lamps/lamp.gltf"]),
        (from.join("lamps"), ["."]),
        (from.join("office_seats"), ["stool.gltf"]),
    ] {
        let found = validated(&from, &args, 1);
        assert_eq!(names(&found, 0), [words], "{args:?}");
    }
}

#[test]
fn a_setting_that_goes_over_a_limit_is_named() {
    let folder = folder(&[("stool.kasset", SCRIPT)]);
    let from = folder.path();
    // As it is written, it has 6 parts. With 6 legs it has 9, and with 9 boards 14.
    limit(&folder, "[limits]\nparts = 8\nwidth = [0, 0.6]\n");
    for args in [&["stool.kasset"][..], &[".", "--trust"]] {
        let found = validated(from, args, 1);
        let model = &found["models"][0];
        assert_eq!(model["error"], Value::Null, "{args:?}");
        assert_eq!(model["broken"], json!([]), "{args:?}");
        let all = over(model);
        let messages: Vec<_> = all.iter().map(|it| &it["message"]).collect();
        let expected = [
            "with width = 0.7, 0.7 m wide, 0 to 0.6 m",
            "with legs = 6, 9 parts, 8 at most",
        ];
        assert_eq!(messages, expected, "{args:?}");
        assert_eq!(all[1]["limit"]["has"], 9);
        assert_eq!(all[1]["place"], "kassets.toml:2");
    }

    // As it is written it is over already: no setting is named.
    limit(&folder, "[limits]\nparts = 5\n");
    let found = validated(from, &["stool.kasset"], 1);
    let all = over(&found["models"][0]);
    assert_eq!(all.len(), 1, "{found:#}");
    assert_eq!(all[0]["message"], "6 parts, 5 at most");

    // The one of its category, for a script too.
    fs::create_dir(from.join("seats")).unwrap();
    fs::rename(from.join("stool.kasset"), from.join("seats/stool.kasset")).unwrap();
    let limits = "[limits]\nparts = 5\n[limits.categories.Seats]\nparts = 14\n";
    limit(&folder, limits);
    validated(from, &["seats/stool.kasset"], 0);
    validated(from, &[".", "--trust"], 0);
}

#[test]
fn a_limit_is_written_and_the_rest_keeps_its_bytes() {
    let folder = folder(&[]);
    let from = folder.path();
    let mine =
        "# mine\n[limits] # ours\nparts = 12 # why\n\n[categories]\n\"seats/\" = \"Seats\"\n";
    limit(&folder, mine);
    assert_eq!(
        said(from, &["limits", "set", "triangles", "20000"]),
        "triangles: 20,000 at most\nwritten: kassets.toml\n"
    );
    let more = mine.replace("# why\n", "# why\ntriangles = 20000\n");
    assert_eq!(kept(&folder), more);
    said(from, &["limits", "set", "parts", "9"]);
    let more = more.replace("parts = 12", "parts = 9");
    assert_eq!(kept(&folder), more);
    let again = said(from, &["limits", "set", "parts", "9"]);
    assert_eq!(again, "nothing to change\n");

    let seats = ["--category", "seats"];
    let height = ["limits", "set", "height", "40cm", "1.4m"];
    assert_eq!(
        said(from, &[&height[..], &seats].concat()),
        "height: 0.4 to 1.4 m for seats\nwritten: kassets.toml\n"
    );
    let table = "\n[limits.categories.\"seats\"]\nheight = [0.4, 1.4]\n";
    assert_eq!(kept(&folder), format!("{more}{table}"));
    // However it is written, it is the same category.
    let triangles = ["limits", "set", "triangles", "8000", "--category", "SEATS"];
    let output = run(from, &[&triangles[..], &["--json"]].concat());
    let expected = json!({
        "version": 1,
        "error": null,
        "action": "written",
        "changed": ["triangles"],
        "file": "kassets.toml",
        "limits": [
            {"name": "triangles", "category": null, "value": 20000, "line": 4},
            {"name": "parts", "category": null, "value": 9, "line": 3},
            {"name": "triangles", "category": "seats", "value": 8000, "line": 11},
            {"name": "height", "category": "seats", "value": [0.4, 1.4], "line": 10},
        ],
    });
    assert_eq!(document(&output), expected);
    assert_eq!(kept(&folder), format!("{more}{table}triangles = 8000\n"));
    assert_eq!(
        said(from, &["limits"]),
        "triangles  20,000 at most\n\
         parts      9 at most\n\
         triangles  8,000 at most for seats\n\
         height     0.4 to 1.4 m for seats\n"
    );

    // Taken back, all that others wrote is as it was.
    let unset = ["limits", "unset", "triangles", "height"];
    assert_eq!(
        said(from, &[&unset[..], &seats].concat()),
        "triangles: 20,000 at most, by the project\nheight: no limit\nwritten: kassets.toml\n"
    );
    assert_eq!(kept(&folder), more);
    said(from, &["limits", "unset", "triangles"]);
    said(from, &["limits", "set", "parts", "12"]);
    assert_eq!(kept(&folder), mine);
    let none = said(from, &["limits", "unset", "names"]);
    assert_eq!(none, "nothing to change\n");

    // The file comes with the first one, and goes away with the last.
    fs::remove_file(from.join("kassets.toml")).unwrap();
    said(from, &["limits", "set", "names", "kebab-case"]);
    assert_eq!(kept(&folder), "[limits]\nnames = \"kebab-case\"\n");
    assert_eq!(
        said(from, &["limits", "unset", "names"]),
        "names: no limit\nremoved: kassets.toml, no limit is left\n"
    );
    assert!(!from.join("kassets.toml").exists());

    // How far a piece may be is a length, typed with its unit as a side is.
    assert_eq!(
        said(from, &["limits", "set", "apart", "2mm"]),
        "apart: 2 mm at most\nwritten: kassets.toml\n"
    );
    assert_eq!(kept(&folder), "[limits]\napart = 0.002\n");
    said(from, &["limits", "unset", "apart"]);
    assert!(!from.join("kassets.toml").exists());

    // What makes no sense is a wrong command, and nothing is written.
    let wrong: [&[&str]; 18] = [
        &["set", "triangles", "-5"],
        &["set", "triangles", "many"],
        &["set", "triangles", "1.5"],
        &["set", "triangles", "1", "2"],
        &["set", "triangles"],
        &["set", "memory_mb", "inf"],
        &["set", "stretch", "0.5"],
        &["set", "stretch_share", "120"],
        &["set", "height", "1.4m", "40cm"],
        &["set", "height", "1.4m"],
        &["set", "height", "0.4", "1.4"],
        &["set", "apart", "2"],
        &["set", "apart", "-1mm"],
        &["set", "names", "Snake_Case"],
        &["set", "legs", "4"],
        &["set", "parts", "4", "--category", " "],
        &["unset"],
        &["unset", "legs"],
    ];
    for args in wrong {
        let output = run(from, &[&["limits"][..], args].concat());
        let said = text(&output.stderr);
        assert_eq!(output.status.code(), Some(2), "{args:?}: {said}");
        assert!(!from.join("kassets.toml").exists(), "{args:?}");
    }

    // Nor through a link that leads out of the project.
    let elsewhere = TempDir::new().unwrap();
    let theirs = elsewhere.path().join("theirs.toml");
    fs::write(&theirs, "").unwrap();
    symlink(&theirs, from.join("kassets.toml")).unwrap();
    let output = run(from, &["limits", "set", "parts", "4", "--json"]);
    assert_eq!(output.status.code(), Some(3));
    assert_eq!(document(&output)["error"]["kind"], "unreadable");
    assert_eq!(fs::read_to_string(&theirs).unwrap(), "");
}

#[test]
fn a_table_that_is_not_understood_is_said_and_judges_nothing() {
    let folder = folder(&[("seats/stool.gltf", &stool())]);
    let from = folder.path();
    // The model goes over the first line of each, which is right.
    for (wrong, line) in [
        ("triangle = 3", "line 3"),
        ("textures = -1", "line 3"),
        ("textures = \"few\"", "line 3"),
        ("height = [1.4, 0.4]", "line 3"),
        ("names = \"Snake_Case\"", "line 3"),
        ("[limits.categories.Seats]\nparts = 2\nlegs = 4", "line 5"),
        (
            "[limits.categories.Seats]\nparts = 2\n[limits.categories.seats]\nparts = 3",
            "line 5",
        ),
        // Whose limits they are is not known.
        (
            "[limits.categories.Seats]\nparts = 2\n[categories]\n\"seats/\" = 3",
            "line 6",
        ),
    ] {
        let toml = format!("[limits]\nparts = 1\n{wrong}\n\n[scale]\n\"seats/\" = 2\n");
        limit(&folder, &toml);
        let output = run(from, &["validate", ".", "--json"]);
        assert_eq!(output.status.code(), Some(3), "{wrong}");
        let found = document(&output);
        let why = found["not_judged"].as_str().unwrap_or_default();
        assert!(why.contains(line), "{wrong}: {found:#}");
        assert!(over(&found["models"][0]).is_empty(), "{wrong}: {found:#}");
        let warnings = text(&output.stderr);
        assert_eq!(warnings.matches("kassets.toml").count(), 1, "{warnings}");
        assert!(warnings.contains("No limit is judged"), "{warnings}");

        // The sizes are still corrected.
        assert_eq!(found["not_corrected"], Value::Null, "{wrong}");
        let output = run(from, &["inspect", "seats/stool.gltf", "--json"]);
        assert_eq!(document(&output)["size_m"]["height"], 2.0, "{wrong}");

        if wrong.contains("[categories]") {
            continue;
        }
        // The categories are too, and it is never written over.
        assert_eq!(said(from, &["categories"]), "1  Seats\n", "{wrong}");
        for args in [&["limits"][..], &["limits", "set", "parts", "3"]] {
            let output = run(from, &[args, &["--json"]].concat());
            assert_eq!(output.status.code(), Some(3), "{wrong}");
            let error = &document(&output)["error"];
            assert_eq!(error["kind"], "not_understood", "{wrong}");
        }
        assert_eq!(kept(&folder), toml);
    }
}

#[test]
fn a_density_is_set_as_two_numbers() {
    let folder = folder(&[]);
    let from = folder.path();
    assert_eq!(
        said(from, &["limits", "set", "density", "400", "1200"]),
        "density: 400 to 1200 pixels by metre\nwritten: kassets.toml\n"
    );
    assert_eq!(kept(&folder), "[limits]\ndensity = [400, 1200]\n");
    let seats = ["--category", "Seats"];
    let set = ["limits", "set", "density", "51.2", "64"];
    assert_eq!(
        said(from, &[&set[..], &seats].concat()),
        "density: 51.2 to 64 pixels by metre for Seats\nwritten: kassets.toml\n"
    );
    let before = kept(&folder);
    let wrong: [&[&str]; 4] = [&["400"], &["1200", "400"], &["-1", "400"], &["40cm", "1m"]];
    for value in wrong {
        let output = run(from, &[&["limits", "set", "density"][..], value].concat());
        let said = text(&output.stderr);
        assert_eq!(output.status.code(), Some(2), "{value:?}: {said}");
        assert_eq!(kept(&folder), before, "{value:?}");
    }
}

/// The triangle with a picture that goes five times across it, and once along it.
fn stretched() -> String {
    let uvs = "data:application/octet-stream;base64,AAAAAAAAAAAAAKBAAAAAAAAAAAAAAIA/";
    let more = json!({
        "meshes": [{"primitives": [
            {"attributes": {"POSITION": 0, "TEXCOORD_0": 1}, "material": 0},
        ]}],
        "materials": [{
            "name": "wood",
            "pbrMetallicRoughness": {"baseColorTexture": {"index": 0}},
        }],
        "textures": [{"source": 0}],
        "images": [{"uri": "wood.png"}],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3"},
            {"bufferView": 1, "componentType": 5126, "count": 3, "type": "VEC2"},
        ],
        "bufferViews": [{"buffer": 0, "byteLength": 36}, {"buffer": 1, "byteLength": 24}],
        "buffers": [{"byteLength": 36, "uri": TRIANGLE}, {"byteLength": 24, "uri": uvs}],
    });
    gltf(json!([{"name": "post", "mesh": 0}]), more)
}

#[test]
fn a_list_of_materials_that_is_not_understood_is_said_once() {
    let model = stretched();
    let folder = folder(&[("a.gltf", &model), ("b.gltf", &model)]);
    let from = folder.path();
    paint(&from.join("wood.png"), 64, 64);
    let kinds = |found: &Value, model: usize| -> Vec<Value> {
        let findings = found["models"][model]["findings"].as_array().unwrap();
        let kinds = findings.iter().map(|it| it["kind"].clone());
        // The triangle has no normals.
        kinds.filter(|kind| kind != "no_normals").collect()
    };

    limit(&folder, "[checks]\nleave_out = [\"wood\"]\n");
    let found = validated(from, &["."], 0);
    assert_eq!(kinds(&found, 0), [] as [&str; 0]);
    assert_eq!(found["not_left_out"], Value::Null);

    limit(&folder, "[checks]\nleave_out = [\"wood\", 3]\n");
    let output = run(from, &["validate", ".", "--json"]);
    // It is a warning, and so is what it did not leave out.
    assert_eq!(output.status.code(), Some(0));
    let found = document(&output);
    for model in [0, 1] {
        assert_eq!(kinds(&found, model), ["stretched"], "{found:#}");
    }
    assert!(found["not_left_out"].as_str().unwrap().contains("line 2"));
    let warnings = text(&output.stderr);
    assert_eq!(warnings.matches("kassets.toml").count(), 1, "{warnings}");
    assert!(warnings.contains("No material is left out"), "{warnings}");

    // Where one model is looked at, it is a finding of the model.
    let output = run(from, &["inspect", "a.gltf", "--json"]);
    let findings = document(&output)["findings"].clone();
    let mut kinds = findings.as_array().unwrap().iter().map(|it| &it["kind"]);
    assert!(kinds.any(|kind| kind == "not_left_out"), "{findings:#}");
}

/// A body of a metre, and a wheel that is `OFFSET` along X, which says what `WHEEL` says.
const CAR: &str = "return ka.model({ version = 1, make = function()\n\
    return ka.part('car', {\n\
    ka.part('body', { ka.box(1, 0.3, 1) }),\n\
    ka.part('wheel', { ka.box(0.1, 0.4, 0.4):move(OFFSET, 0, 0) }WHEEL),\n\
    })\n\
    end })\n";

#[test]
fn a_part_says_how_far_its_pieces_may_be() {
    let car = |offset: &str, wheel: &str| CAR.replace("OFFSET", offset).replace("WHEEL", wheel);
    let folder = folder(&[("car.kasset", &car("0.57", ""))]);
    let from = folder.path();
    limit(&folder, "[limits]\napart = 0.002\n");
    let away = "a piece of the part \"car/wheel\" is";
    let judged = |car: String| {
        fs::write(from.join("car.kasset"), car).unwrap();
        let output = run(from, &["validate", "--json", ".", "--trust"]);
        let found = document(&output);
        let said: Vec<String> = over(&found["models"][0])
            .iter()
            .map(|it| it["message"].as_str().unwrap().to_owned())
            .collect();
        (output.status.code(), said)
    };
    // The wheel is 2 cm from the body, and the project says 2 mm.
    let (code, said) = judged(car("0.57", ""));
    let what = format!("{away} 20 mm away from the part \"car/body\", 2 mm at most");
    assert_eq!((code, said), (Some(1), vec![what]));
    // The wheel says 3 cm.
    let allowing = ", { apart = 0.03 }";
    assert_eq!(judged(car("0.57", allowing)), (Some(0), Vec::new()));
    // Farther than it says, it is said by what the wheel says.
    let (code, said) = judged(car("0.6", allowing));
    let what = format!(
        "{away} 50 mm away from the part \"car/body\", more than the 30 mm that its part allows"
    );
    assert_eq!((code, said), (Some(1), vec![what]));
}

#[test]
fn pieces_of_one_part_that_touch_nothing_are_told_apart() {
    // A hub on each side of the body, in one part, as far from it.
    let car = "return ka.model({ version = 1, make = function()\n\
        return ka.part('car', {\n\
        ka.box(1, 0.3, 1),\n\
        ka.box(0.1, 0.1, 0.1):move(-0.57, 0, 0),\n\
        ka.box(0.1, 0.1, 0.1):move(0.57, 0, 0),\n\
        })\n\
        end })\n";
    let folder = folder(&[("car.kasset", car)]);
    limit(&folder, "[limits]\napart = 0.002\n");
    let output = run(folder.path(), &["validate", "car.kasset", "--json"]);
    assert_eq!(output.status.code(), Some(1));
    let found = document(&output);
    let said: Vec<&str> = over(&found["models"][0])
        .into_iter()
        .map(|it| it["message"].as_str().unwrap())
        .collect();
    let wanted = ["-0.57", "0.57"].map(|x| {
        format!(
            "a piece of the part \"car\", around ({x}, 0, 0), is 20 mm away from the rest of it, \
             2 mm at most"
        )
    });
    assert_eq!(said, wanted);
}
