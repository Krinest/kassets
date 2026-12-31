//! `ka inspect`, through the real binary, on the demo chair and on small files written here.

mod common;

use std::ffi::OsStr;
use std::fs;
use std::io::Read;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::process::Stdio;

use serde_json::{Value, json};
use tempfile::TempDir;

use common::{command, demo, document, gltf, run, text};
use kassets_core::changes::{Changes, Said, Settings, Target, Tint};
use kassets_core::glam::{Mat4, Vec3};
use kassets_core::model::{Material, Mesh, Model, Part, Surface};
use kassets_core::solids::{Budget, Detail, cuboid};
use kassets_core::trials::Trials;
use kassets_core::variants::Variants;
use kassets_core::{Folder, fbx, glb, state};

/// A folder with `model.gltf`, whose one picture is at `picture`.
fn folder_with_a_picture(picture: &str) -> TempDir {
    let folder = TempDir::new().unwrap();
    let more = json!({"images": [{"uri": picture}]});
    let model = gltf(json!([{"name": "thing", "mesh": 0}]), more);
    fs::write(folder.path().join("model.gltf"), model).unwrap();
    folder
}

#[test]
fn inspect_gives_the_chair_in_json() {
    let output = run(&demo(), &["inspect", "chair.glb", "--json"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let kept: Value = serde_json::from_str(include_str!("kept/chair.json")).unwrap();
    assert_eq!(document(&output), kept);
}

#[test]
fn inspect_says_the_chair_in_text() {
    let output = run(&demo(), &["inspect", "chair.glb"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let report = text(&output.stdout);
    assert_eq!(report, include_str!("kept/chair.txt"));
    assert!(!report.contains('\u{1b}'), "no colour");
}

#[test]
fn a_missing_texture_stands_out_in_the_text() {
    let folder = folder_with_a_picture("gone.png");
    let output = run(folder.path(), &["inspect", "model.gltf"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert_eq!(text(&output.stdout), include_str!("kept/missing.txt"));
}

#[test]
fn double_sided_is_said_when_the_materials_differ() {
    let said = |sides: [bool; 2]| {
        let folder = TempDir::new().unwrap();
        let materials: Vec<_> = sides
            .iter()
            .map(|two| json!({"doubleSided": two}))
            .collect();
        let model = gltf(json!([{"mesh": 0}]), json!({"materials": materials}));
        fs::write(folder.path().join("model.gltf"), model).unwrap();
        let report = text(&run(folder.path(), &["inspect", "model.gltf"]).stdout);
        report.matches("double sided").count()
    };
    assert_eq!(said([true, true]), 0);
    assert_eq!(said([true, false]), 1);
}

#[test]
fn a_long_list_is_cut_with_its_count_in_the_text() {
    let folder = TempDir::new().unwrap();
    let mut nodes = vec![json!({"children": (1..100).collect::<Vec<_>>()})];
    // Each of another size: those that are the same are in one row.
    nodes.extend(
        (1..100).map(|size| json!({"name": "leg", "mesh": 0, "scale": [size, size, size]})),
    );
    let model = gltf(Value::from(nodes), json!({}));
    fs::write(folder.path().join("many.gltf"), model).unwrap();

    let report = text(&run(folder.path(), &["inspect", "many.gltf"]).stdout);
    assert!(report.contains("\nparts (100)\n"), "{report}");
    assert_eq!(report.matches("leg").count(), 39, "{report}");
    let cut = "\n  … 60 more, all listed with --json\n";
    assert!(report.contains(cut), "{report}");
}

#[test]
fn inspect_reads_the_chair_in_fbx_too() {
    let facts = |file: &str| {
        let output = run(&demo(), &["inspect", file, "--json"]);
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        document(&output)
    };
    let (glb, fbx) = (facts("chair.glb"), facts("chair.fbx"));
    for side in ["width", "depth", "height"] {
        let metres = |found: &Value| found["size_m"][side].as_f64().unwrap();
        assert!((metres(&glb) - metres(&fbx)).abs() < 1e-4, "{side}");
    }
    assert_eq!(fbx["triangles"], glb["triangles"]);
    // Two formats need not list brothers in the same order.
    let parts = |found: &Value| {
        let parts = found["parts"].as_array().unwrap().iter();
        let mut parts: Vec<_> = parts
            .map(|part| (part["path"].to_string(), part["triangles"].as_u64()))
            .collect();
        parts.sort();
        parts
    };
    assert_eq!(parts(&fbx), parts(&glb));
}

#[test]
fn a_finding_without_a_place_shows_none() {
    let folder = TempDir::new().unwrap();
    // A version nobody knows is said of the file as a whole. A text file states it in its first line.
    let model = "; FBX 8.0.0 project file\n\
        FBXHeaderExtension:  {\n\tFBXHeaderVersion: 1003\n\tFBXVersion: 8000\n}\n\
        Objects:  {\n}\nConnections:  {\n}\n";
    fs::write(folder.path().join("new.fbx"), model).unwrap();

    let output = run(folder.path(), &["inspect", "new.fbx", "--json"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let found = &document(&output)["findings"][0];
    assert_eq!(found["kind"], "not_read");
    assert_eq!(found["place"], Value::Null);
    let message = found["message"].as_str().unwrap();
    let said = text(&output.stderr);
    let line = format!("warning: new.fbx: {message}\n");
    assert!(said.contains(&line), "{said}");

    let output = run(folder.path(), &["inspect", "new.fbx"]);
    let report = text(&output.stdout);
    assert!(report.contains(&format!("\n  {message}\n")), "{report}");
}

#[test]
fn an_unreadable_file_exits_3_and_is_named() {
    let folder = TempDir::new().unwrap();
    let more = json!({"buffers": [{"byteLength": 36, "uri": "gone.bin"}]});
    let model = gltf(json!([{"mesh": 0}]), more);
    fs::write(folder.path().join("cut.gltf"), model).unwrap();
    fs::create_dir(folder.path().join("folder.glb")).unwrap();

    for (file, place) in [
        ("nothing.glb", Value::Null),
        ("folder.glb", Value::Null),
        ("cut.gltf", json!("buffers[0]")),
    ] {
        let output = run(folder.path(), &["inspect", file]);
        assert_eq!(output.status.code(), Some(3), "{file}");
        assert!(output.stdout.is_empty(), "{file}");
        assert!(text(&output.stderr).contains(file), "{file}");

        let output = run(folder.path(), &["inspect", file, "--json"]);
        assert_eq!(output.status.code(), Some(3), "{file}");
        let document = document(&output);
        assert_eq!(document["version"], 1);
        assert_eq!(document["error"]["kind"], "unreadable");
        assert_eq!(document["error"]["file"], file);
        assert_eq!(document["error"]["place"], place);
    }
}

#[test]
fn a_model_with_errors_exits_1_and_says_where() {
    let folder = TempDir::new().unwrap();
    let model = gltf(json!([{"mesh": 7}]), json!({}));
    fs::write(folder.path().join("wrong.gltf"), model).unwrap();
    fs::write(folder.path().join("chair.fbx"), "words, not a model").unwrap();

    let output = run(folder.path(), &["inspect", "wrong.gltf", "--json"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(document(&output)["error"]["kind"], "damaged");
    assert_eq!(document(&output)["error"]["place"], "nodes[0]");

    let output = run(folder.path(), &["inspect", "wrong.gltf"]);
    assert!(text(&output.stderr).contains("wrong.gltf: nodes[0]: "));

    let output = run(folder.path(), &["inspect", "chair.fbx", "--json"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(document(&output)["error"]["kind"], "not_read");
}

#[test]
fn json_is_alone_on_the_standard_output() {
    let folder = folder_with_a_picture("gone.png");
    let output = run(folder.path(), &["inspect", "model.gltf", "--json"]);
    assert_eq!(output.status.code(), Some(0), "warnings are not errors");
    let found = document(&output);
    assert_eq!(found["findings"][0]["kind"], "not_found");
    assert_eq!(found["findings"][0]["place"], "images[0]");
    assert_eq!(found["findings"][0]["count"], 1);
    assert_eq!(found["textures"][0]["source"], "missing");
    assert_eq!(found["textures"][0]["named"], "gone.png");
    assert!(text(&output.stderr).contains("warning: model.gltf: images[0]: "));

    // A wrong command answers in JSON too.
    for args in [
        &["inspect", "--json"][..],
        &["inspect", "model.gltf", "--json", "--nothing"],
        &["--json"],
    ] {
        let output = run(folder.path(), args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert_eq!(document(&output)["error"]["kind"], "usage", "{args:?}");
        assert!(!output.stderr.is_empty(), "{args:?}");
    }
}

#[test]
fn ka_and_kassets_answer_the_same() {
    let links = TempDir::new().unwrap();
    let ka = links.path().join("ka");
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_kassets"), &ka).unwrap();
    let ka_run = |args: &[&str]| command(&ka, &demo(), &links).args(args).output().unwrap();

    for args in [
        &["inspect", "chair.glb"][..],
        &["inspect", "chair.glb", "--json"],
        &["inspect", "nothing.glb", "--json"],
        &["--version"],
    ] {
        let (one, other) = (ka_run(args), run(&demo(), args));
        assert_eq!(one.status.code(), other.status.code(), "{args:?}");
        assert_eq!(text(&one.stdout), text(&other.stdout), "{args:?}");
        assert_eq!(text(&one.stderr), text(&other.stderr), "{args:?}");
    }
    // Only the help says the name it was started by.
    assert!(text(&ka_run(&["--help"]).stdout).contains("Usage: ka "));
    assert!(text(&run(&demo(), &["--help"]).stdout).contains("Usage: kassets "));
}

#[test]
fn textures_elsewhere_are_read_with_the_folder_given() {
    let folder = TempDir::new().unwrap();
    let models = folder.path().join("models");
    fs::create_dir_all(folder.path().join("textures")).unwrap();
    fs::create_dir(&models).unwrap();
    fs::write(folder.path().join("textures/wood.png"), "a picture").unwrap();
    let more = json!({"images": [{"uri": "../textures/wood.png"}]});
    let model = gltf(json!([{"mesh": 0}]), more);
    fs::write(models.join("model.gltf"), model).unwrap();

    let found = document(&run(&models, &["inspect", "model.gltf", "--json"]));
    assert_eq!(found["textures"][0]["source"], "missing");
    assert_eq!(found["findings"][0]["kind"], "outside");

    let args = ["inspect", "model.gltf", "--folder", "..", "--json"];
    let found = document(&run(&models, &args));
    assert_eq!(found["model"], "models/model.gltf");
    assert_eq!(found["textures"][0]["source"], "file");
    assert_eq!(found["textures"][0]["path"], "textures/wood.png");
    assert_eq!(found["textures"][0]["found"], "path");
}

#[test]
fn inspect_says_how_a_texture_was_found() {
    let folder = TempDir::new().unwrap();
    fs::write(folder.path().join("wood.png"), "a picture").unwrap();
    let more = json!({"images": [{"uri": "gone/wood.png"}]});
    let model = gltf(json!([{"mesh": 0}]), more);
    fs::write(folder.path().join("model.gltf"), model).unwrap();

    let found = document(&run(folder.path(), &["inspect", "model.gltf", "--json"]));
    assert_eq!(found["textures"][0]["found"], "name");
    // Only what there is to say of the geometry: the texture is no warning.
    assert_eq!(found["findings"].as_array().unwrap().len(), 1);
    assert_eq!(found["findings"][0]["kind"], "no_normals");

    let output = run(folder.path(), &["inspect", "model.gltf"]);
    assert!(text(&output.stdout).contains("found by name"));
}

#[test]
fn a_model_outside_the_folder_exits_2() {
    let folder = folder_with_a_picture("gone.png");
    let elsewhere = TempDir::new().unwrap();
    let args = [
        OsStr::new("inspect"),
        OsStr::new("model.gltf"),
        OsStr::new("--folder"),
        elsewhere.path().as_os_str(),
    ];
    let output = run(folder.path(), &args);
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert!(text(&output.stderr).contains("model.gltf"));
}

#[test]
fn names_from_a_file_cannot_act_on_the_terminal() {
    let folder = TempDir::new().unwrap();
    let nodes = json!([{"name": "red\u{1b}[31m\nline", "mesh": 0}]);
    // Not UTF-8, which a file of Linux may well be.
    let name = OsStr::from_bytes(b"ch\xffair.gltf");
    fs::write(folder.path().join(name), gltf(nodes, json!({}))).unwrap();

    let args = [OsStr::new("inspect"), name];
    let output = run(folder.path(), &args);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let report = text(&output.stdout);
    assert!(!report.contains('\u{1b}'));
    assert!(report.contains("red\\u{1b}[31m\\nline"), "{report}");

    let args = [OsStr::new("inspect"), name, OsStr::new("--json")];
    let found = document(&run(folder.path(), &args));
    assert_eq!(found["parts"][0]["name"], "red\u{1b}[31m\nline");
    assert_eq!(found["model"], "ch\u{fffd}air.gltf");
}

#[test]
fn a_closed_pipe_is_not_an_error() {
    let folder = TempDir::new().unwrap();
    // Far more text than a pipe holds, though the lists of the text are cut.
    let name = "a part among many others ".repeat(100);
    let mut nodes = vec![json!({"children": (1..5000).collect::<Vec<_>>()})];
    nodes.resize(5000, json!({"name": name, "mesh": 0}));
    let model = gltf(Value::from(nodes), json!({}));
    fs::write(folder.path().join("many.gltf"), model).unwrap();

    for args in [
        &["inspect", "many.gltf"][..],
        &["inspect", "many.gltf", "--json"],
    ] {
        let home = TempDir::new().unwrap();
        let binary = Path::new(env!("CARGO_BIN_EXE_kassets"));
        let mut child = command(binary, folder.path(), &home)
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut first = [0; 16];
        let mut out = child.stdout.take().unwrap();
        out.read_exact(&mut first).unwrap();
        drop(out);
        let output = child.wait_with_output().unwrap();
        assert_eq!(output.status.code(), Some(0), "{args:?}");
        // The model has warnings; a broken pipe adds nothing to them.
        let said = text(&output.stderr);
        assert!(said.lines().all(|l| l.starts_with("warning: ")), "{said}");
    }
}

#[test]
fn inspect_lists_the_variants() {
    let (folder, home) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let real = fs::canonicalize(folder.path()).unwrap();
    // The project is the folder above the one of the model.
    let seats = real.join("seats");
    fs::create_dir(&seats).unwrap();
    let nodes = json!([{"name": "thing", "mesh": 0}]);
    let model = seats.join("chair.gltf");
    fs::write(&model, gltf(nodes, json!({}))).unwrap();
    let inspect = |more: &[&str]| {
        let binary = Path::new(env!("CARGO_BIN_EXE_kassets"));
        let args = ["inspect", "chair.gltf"];
        let output = command(binary, &seats, &home)
            .args(args)
            .args(more)
            .output();
        let output = output.expect("kassets starts");
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        output
    };

    // Without any: no line, and an empty list.
    let shown = text(&inspect(&[]).stdout);
    assert!(!shown.contains("variants"), "{shown}");
    let found = document(&inspect(&["--json"]));
    assert_eq!(found["variants"], json!([]));
    assert_eq!(found["unread_variants"], json!([]));

    let tint = |changes: &mut Changes, target: Target| {
        let settings = Settings {
            tint: Some(Said::To(Tint([1, 2, 3]))),
            ..Settings::default()
        };
        changes.put(target, settings);
    };
    let root = Folder::open(&real).unwrap();
    fs::create_dir_all(real.join("kassets/variants")).unwrap();
    let variants = Variants::of(&root).unwrap();
    let mut changes = Changes::default();
    tint(&mut changes, Target::Model);
    let blue = variants.keep(&model, "Blue", &changes).unwrap();
    tint(&mut changes, Target::Object("thing_left".into()));
    let old = variants.keep(&model, "Old", &changes).unwrap();
    fs::write(real.join("kassets/variants/broken.toml"), "<<<<<<< HEAD\n").unwrap();
    // Another model has one too.
    let other = seats.join("other.gltf");
    fs::copy(&model, &other).unwrap();
    variants.keep(&other, "Elsewhere", &changes).unwrap();

    let state = state::path(Some(home.path().as_os_str()), None).unwrap();
    let opened = Folder::open(&seats).unwrap();
    let variant = Variants::of(&opened).unwrap().open(&blue.file).unwrap();
    let trial = Trials::beside(&state).open_on(&opened, &variant).unwrap();
    trial.file.give(Changes::default());
    trial.file.write().unwrap();

    let output = inspect(&["--json"]);
    let found = document(&output);
    let (blue, old) = (format!("{}.toml", blue.file), format!("{}.toml", old.file));
    let lost = json!([{
        "object": "thing_left",
        "material": null,
        "likely": {"object": "thing", "material": null},
    }]);
    assert_eq!(
        found["variants"],
        json!([
            {"name": "Blue", "file": blue, "settings": 0, "changes": 1, "lost": [],
             "patterns_alone": [], "has_trial": true},
            {"name": "Old", "file": old, "settings": 0, "changes": 2, "lost": lost,
             "patterns_alone": [], "has_trial": false},
        ])
    );
    // One that is not understood is said, and the others are listed all the same.
    let unread = &found["unread_variants"];
    assert_eq!(unread.as_array().unwrap().len(), 1, "{unread}");
    assert_eq!(unread[0]["file"], "kassets/variants/broken.toml");
    let said = text(&output.stderr);
    assert!(said.contains("broken.toml"), "{said}");

    let shown = text(&inspect(&[]).stdout);
    let at = shown
        .find("\nvariants (2)\n")
        .unwrap_or_else(|| panic!("{shown}"));
    let lines: Vec<_> = shown[at + 1..].lines().collect();
    let words = |line: &str| line.split_whitespace().collect::<Vec<_>>().join(" ");
    assert_eq!(words(lines[1]), format!("Blue {blue} 1 change; a trial"));
    assert_eq!(words(lines[2]), format!("Old {old} 2 changes; 1 part gone"));
    assert_eq!(
        words(lines[3]),
        "gone: object `thing_left`; it may be object `thing`"
    );
}

/// A box of one metre, whose triangles and normals look inward when asked.
fn a_box(is_inside_out: bool) -> Model {
    let budget = &mut Budget::default();
    let solid = cuboid([1.0; 3], 0.0, Detail::Fine, budget).unwrap();
    let mut surface = solid.surface(None, budget).unwrap();
    surface.material = Some(0);
    if is_inside_out {
        surface.triangles.iter_mut().for_each(|it| it.swap(1, 2));
        surface.normals.iter_mut().for_each(|it| *it = -*it);
    }
    Model {
        parts: vec![Part {
            name: "crate".into(),
            rank: 1,
            parent: None,
            local: Mat4::IDENTITY,
            world: Mat4::IDENTITY,
            mesh: Some(0),
            volume: None,
        }],
        meshes: vec![Mesh {
            name: "crate".into(),
            surfaces: vec![surface],
        }],
        materials: vec![Material {
            name: "wood".into(),
            ..Material::default()
        }],
        ..Model::default()
    }
}

/// Two open skins that share their rim: each has its outside, and the inner one shows it to the wall.
const CUP: &str = r#"local round = { soft = 2 }
local clay = ka.material("clay", {})
local outer = { ka.ring(0.2, 0.2, 0, round), ka.ring(0.2, 0.2, 0.1, round), ka.ring(0.16, 0.16, 0.1, round) }
local inner = { ka.ring(0.16, 0.16, 0.01, round), ka.ring(0.16, 0.16, 0.1, round) }
return ka.model({ version = 1, settings = {}, make = function()
	return ka.part("cup", {
		ka.skin(outer, { open = "end" }):paint(clay),
		ka.skin(inner, { open = "end" }):paint(clay),
	})
end })
"#;

#[test]
fn a_part_turned_inside_out_is_said() {
    let folder = TempDir::new().unwrap();
    let at = |name: &str| folder.path().join(name);
    fs::write(at("cup.kasset"), CUP).unwrap();
    for (name, is_wrong) in [("wrong", true), ("right", false)] {
        let model = a_box(is_wrong);
        let options = glb::Options::default();
        glb::write(&model, &at(&format!("{name}.glb")), &options).unwrap();
        fbx::write(&model, &at(&format!("{name}.fbx")), false).unwrap();
    }
    let whole = "the part \"crate\" is inside out";
    let wall = " triangles of the part \"cup\" are inside out";
    for (file, part, expected) in [
        ("cup.kasset", "cup", wall),
        ("wrong.glb", "crate", whole),
        ("wrong.fbx", "crate", whole),
    ] {
        let output = run(folder.path(), &["inspect", file, "--json"]);
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        let findings = document(&output)["findings"].clone();
        println!("{file}: {findings:#}");
        assert_eq!(findings.as_array().unwrap().len(), 1, "{file}");
        let finding = &findings[0];
        assert_eq!(finding["kind"], "inside_out");
        assert_eq!(finding["object"], part);
        assert_eq!(finding["material"], Value::Null);
        assert_eq!(finding["place"], Value::Null);
        assert!(finding["message"].as_str().unwrap().ends_with(expected));

        // In the text, and by the other command, where it is no error.
        let output = run(folder.path(), &["inspect", file]);
        assert!(text(&output.stdout).contains(expected), "{file}");
        let output = run(folder.path(), &["validate", file, "--json"]);
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        assert_eq!(document(&output)["models"][0]["findings"], findings);
    }
    for file in ["right.glb", "right.fbx"] {
        let output = run(folder.path(), &["inspect", file, "--json"]);
        assert_eq!(document(&output)["findings"], json!([]), "{file}");
    }
}

#[test]
fn two_boxes_that_touch_are_counted_and_no_fault() {
    let folder = TempDir::new().unwrap();
    let words = |line: &str| line.split_whitespace().collect::<Vec<_>>().join(" ");
    let with = "part triangles same corners materials";
    let without = "part triangles materials";
    for (name, up, count, titles, row) in [
        ("one_on_the_other", 1.0_f32, 2, with, "crate 24 2 wood"),
        ("in_the_same_place", 0.0, 12, with, "crate 24 12 wood"),
        ("apart", 2.0, 0, without, "crate 24 wood"),
    ] {
        let mut model = a_box(false);
        let mut other = model.meshes[0].surfaces[0].clone();
        other.positions.iter_mut().for_each(|at| at.y += up);
        model.meshes[0].surfaces.push(other);
        let files = [format!("{name}.glb"), format!("{name}.fbx")];
        let at = |file: &str| folder.path().join(file);
        glb::write(&model, &at(&files[0]), &glb::Options::default()).unwrap();
        fbx::write(&model, &at(&files[1]), false).unwrap();

        for file in files.iter().map(String::as_str) {
            let output = run(folder.path(), &["inspect", file, "--json"]);
            assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
            let found = document(&output);
            assert_eq!(found["parts"][0]["triangles"], 24, "{file}");
            assert_eq!(found["parts"][0]["same_corners"], count, "{file}");
            assert_eq!(found["findings"], json!([]), "{file}");

            let report = text(&run(folder.path(), &["inspect", file]).stdout);
            let lines: Vec<String> = report.lines().map(words).collect();
            assert!(lines.iter().any(|line| line == titles), "{report}");
            assert!(lines.iter().any(|line| line == row), "{report}");

            let output = run(folder.path(), &["validate", file, "--json"]);
            assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
            assert_eq!(document(&output)["models"][0]["findings"], json!([]));
        }
    }
}

/// What the library counts is held to the renderer by its own test.
#[test]
fn the_memory_of_a_model_is_said() {
    let folder = folder_with_a_picture("gone.png");
    let output = run(folder.path(), &["inspect", "model.gltf", "--json"]);
    // Three vertices of 56 bytes and a triangle of 12. No material shows the picture.
    let expected = json!({"shapes": 180, "textures": 0});
    assert_eq!(document(&output)["memory_bytes"], expected);
    fs::write(folder.path().join("bad.glb"), "no").unwrap();
    let output = run(folder.path(), &["validate", ".", "--json"]);
    let models = document(&output)["models"].clone();
    assert_eq!(models[0]["memory_bytes"], Value::Null, "{models:#}");
    assert_eq!(models[1]["memory_bytes"], expected);
}

/// Boxes in one mesh: the size of each, and where its middle is.
fn boxes(all: &[([f64; 3], Vec3)]) -> Vec<Surface> {
    let made = all.iter().map(|&(size, middle)| {
        let budget = &mut Budget::default();
        let solid = cuboid(size, 0.0, Detail::Fine, budget).unwrap();
        let mut surface = solid.surface(None, budget).unwrap();
        surface.material = Some(0);
        surface.positions.iter_mut().for_each(|at| *at += middle);
        surface
    });
    made.collect()
}

/// A post with an arm on two sides: no turn makes it its mirror.
fn armrest() -> Vec<Surface> {
    boxes(&[
        ([0.1, 0.5, 0.1], Vec3::ZERO),
        ([0.3, 0.1, 0.1], Vec3::new(0.2, 0.2, 0.0)),
        ([0.1, 0.1, 0.2], Vec3::new(0.0, 0.0, 0.15)),
    ])
}

fn leg() -> Vec<Surface> {
    boxes(&[([0.05, 0.4, 0.05], Vec3::ZERO)])
}

fn at(x: f32, z: f32) -> Mat4 {
    Mat4::from_translation(Vec3::new(x, 0.0, z))
}

/// Writes `chair.glb`, a chair of wood. Each piece has its name, the one that holds it, its place
/// and its mesh. The first one, 0, is the chair.
fn chair_of(meshes: Vec<Vec<Surface>>, pieces: &[(&str, usize, Mat4, usize)]) -> TempDir {
    let mut model = a_box(false);
    let meshes = meshes.into_iter().map(|surfaces| Mesh {
        name: "piece".into(),
        surfaces,
    });
    model.meshes = meshes.collect();
    model.parts[0].name = "chair".into();
    model.parts[0].mesh = None;
    for &(name, parent, local, mesh) in pieces {
        model.parts.push(Part {
            name: name.into(),
            rank: 1,
            parent: Some(parent),
            local,
            world: model.parts[parent].world * local,
            mesh: Some(mesh),
            volume: None,
        });
    }
    let folder = TempDir::new().unwrap();
    let file = folder.path().join("chair.glb");
    glb::write(&model, &file, &glb::Options::default()).unwrap();
    folder
}

/// What the JSON says of the objects that are the same, and the rows of the parts in the text, with
/// one space between their cells.
fn same_in(folder: &Path) -> (Value, Vec<String>) {
    let output = run(folder, &["inspect", "chair.glb", "--json"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let same = document(&output)["same"].clone();
    let report = text(&run(folder, &["inspect", "chair.glb"]).stdout);
    println!("{report}{same:#}");
    let parts = report.split("\n\n").find(|it| it.starts_with("parts ("));
    let words = |line: &str| line.split_whitespace().collect::<Vec<_>>().join(" ");
    (same, parts.unwrap().lines().map(words).collect())
}

#[test]
fn inspect_says_the_objects_that_are_the_same() {
    let mirror = Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0));
    let turned = Mat4::from_rotation_y(0.3);
    let back = boxes(&[([0.5, 0.6, 0.04], Vec3::ZERO)]);
    let folder = chair_of(
        vec![armrest(), back, leg()],
        &[
            ("arm_left", 0, at(-1.0, 0.0), 0),
            ("arm_right", 0, at(1.0, 0.0) * mirror, 0),
            ("back", 0, at(0.0, -1.0), 1),
            ("leg_1", 0, at(-1.0, 1.0), 2),
            ("leg_2", 0, at(0.0, 1.0) * turned, 2),
            ("leg_3", 0, at(1.0, 1.0), 2),
        ],
    );
    let (same, rows) = same_in(folder.path());
    let expected = json!({
        "groups": [
            [
                {"path": "chair/arm_left", "mirrored": false},
                {"path": "chair/arm_right", "mirrored": true},
            ],
            [
                {"path": "chair/leg_1", "mirrored": false},
                {"path": "chair/leg_2", "mirrored": false},
                {"path": "chair/leg_3", "mirrored": false},
            ],
        ],
        "complete": true,
    });
    assert_eq!(same, expected);
    // The count is the one of the model, and each name can be read.
    let expected = [
        "parts (7)",
        "part triangles materials the same",
        "chair 0",
        "arm_left 36 wood ×2: arm_right (mirrored)",
        "back 12 wood",
        "leg_1 12 wood ×3: leg_2, leg_3",
    ];
    assert_eq!(rows, expected);
}

#[test]
fn objects_that_are_alone_are_in_no_group() {
    let twice = Mat4::from_scale(Vec3::splat(2.0));
    let folder = chair_of(
        vec![armrest(), leg()],
        &[
            ("arm", 0, at(-1.0, 0.0), 0),
            ("leg", 0, at(0.0, 1.0), 1),
            ("post", 0, at(1.0, 1.0) * twice, 1),
        ],
    );
    let (same, rows) = same_in(folder.path());
    assert_eq!(same, json!({"groups": [], "complete": true}));
    let expected = [
        "parts (4)",
        "part triangles materials",
        "chair 0",
        "arm 36 wood",
        "leg 12 wood",
        "post 12 wood",
    ];
    assert_eq!(rows, expected);
}

#[test]
fn a_copy_with_its_place_applied_is_in_the_group() {
    let place = at(1.0, 0.5) * Mat4::from_rotation_y(0.7);
    let mut applied = armrest();
    for surface in &mut applied {
        let points = surface.positions.iter_mut();
        points.for_each(|at| *at = place.transform_point3(*at));
        let normals = surface.normals.iter_mut();
        normals.for_each(|normal| *normal = place.transform_vector3(*normal));
    }
    let folder = chair_of(
        vec![armrest(), applied],
        &[
            ("arm", 0, at(-1.0, 0.0), 0),
            ("arm_applied", 0, Mat4::IDENTITY, 1),
        ],
    );
    let (same, rows) = same_in(folder.path());
    let expected = json!([[
        {"path": "chair/arm", "mirrored": false},
        {"path": "chair/arm_applied", "mirrored": false},
    ]]);
    assert_eq!(same["groups"], expected);
    assert_eq!(rows.last().unwrap(), "arm 36 wood ×2: arm_applied");
}

#[test]
fn what_the_same_objects_hold_is_said_when_it_has_other_names() {
    let wheel = boxes(&[([0.04, 0.1, 0.1], Vec3::ZERO)]);
    let folder = chair_of(
        vec![leg(), wheel],
        &[
            ("caster_1", 0, at(-1.0, 0.0), 0),
            ("wheel", 1, at(0.1, 0.0), 1),
            ("caster_2", 0, at(0.0, 0.0), 0),
            ("wheel", 3, at(0.1, 0.0), 1),
            ("caster_3", 0, at(1.0, 0.0), 0),
            ("roller", 5, at(0.1, 0.0), 1),
        ],
    );
    let (same, rows) = same_in(folder.path());
    // The second would only say the first one again, the third one does not.
    let expected = [
        "caster_1 12 wood ×3: caster_2, caster_3",
        "wheel 12 wood ×3: chair/caster_3/roller",
        "caster_3 12 wood",
        "roller 12 wood",
    ];
    assert_eq!(rows[3..], expected);

    let paths = |group: &Value| {
        let paths = group.as_array().unwrap().iter();
        let paths = paths.map(|it| it["path"].as_str().unwrap().to_owned());
        paths.collect::<Vec<_>>()
    };
    let casters = ["chair/caster_1", "chair/caster_2", "chair/caster_3"];
    assert_eq!(paths(&same["groups"][0]), casters);
    let wheels = [
        "chair/caster_1/wheel",
        "chair/caster_2/wheel",
        "chair/caster_3/roller",
    ];
    assert_eq!(paths(&same["groups"][1]), wheels);
}

/// A board of oak, whose picture is a file, on a foot of rubber, which is one colour.
const BOARD: &str = r##"
local oak = ka.material("oak", { texture = { color = "./oak.png" } })
local rubber = ka.material("rubber", { tint = "#313235" })
return ka.model({
	version = 1,
	picture = { density = 100 },
	make = function(s)
		return ka.part("board", {
			ka.box(1, 0.02, 0.5):paint(oak),
			ka.box(0.05, 0.05, 0.05):move(0, -0.035, 0):paint(rubber),
		})
	end,
})
"##;

/// A folder with the board, as it is written and without its picture.
fn folder_with_a_board() -> TempDir {
    let folder = TempDir::new().unwrap();
    let at = |name: &str| folder.path().join(name);
    fs::write(at("board.kasset"), BOARD).unwrap();
    let without = BOARD.replace("\tpicture = { density = 100 },\n", "");
    fs::write(at("plain.kasset"), without).unwrap();
    let texture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/demo/textures/fabric_basecolor.png");
    fs::copy(texture, at("oak.png")).unwrap();
    folder
}

#[test]
fn inspect_says_the_size_of_the_picture() {
    let folder = folder_with_a_board();
    let output = run(folder.path(), &["inspect", "board.kasset", "--json"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let picture = document(&output)["picture"].clone();
    println!("{picture:#}");
    assert_eq!(picture["density"], 100);
    assert_eq!(picture["not_laid"], Value::Null);
    let side = |name: &str| picture[name].as_u64().unwrap();
    let (width, height) = (side("width"), side("height"));
    assert!(width.is_power_of_two() && height.is_power_of_two());
    let on = picture["on_triangles"].as_f64().unwrap();
    assert!(on > 0.0 && on < 100.0, "{on}");
    let islands = picture["islands"].as_array().unwrap();
    let mut area = 0;
    let mut materials = Vec::new();
    for island in islands {
        let [x, y, w, h] = [
            &island["at"][0],
            &island["at"][1],
            &island["size"][0],
            &island["size"][1],
        ]
        .map(|it| it.as_u64().unwrap());
        assert!(x + w <= width && y + h <= height, "{island}");
        assert!(island["islands"].as_u64().unwrap() > 0, "{island}");
        area += w * h;
        let material = island["material"].as_str().unwrap().to_owned();
        let texels = &island["texels_by_metre"];
        match material.as_str() {
            "oak" => assert_eq!(texels.as_f64(), Some(100.0)),
            // One block, with its margin.
            _ => assert_eq!((texels, w, h), (&Value::Null, 12, 12)),
        }
        materials.push(material);
    }
    assert!(area <= width * height);
    materials.dedup();
    assert_eq!(materials.iter().filter(|it| *it == "rubber").count(), 1);
    assert!(materials.contains(&"oak".to_owned()));

    let output = run(folder.path(), &["inspect", "board.kasset"]);
    let said = text(&output.stdout);
    let line = format!("picture    {width} × {height} texels at 100 by metre, {on}% on a triangle");
    assert!(said.contains(&line), "{said}");
    assert!(
        said.contains(&format!("rectangles of the picture ({})", islands.len())),
        "{said}"
    );

    // A script that asks for none has none.
    let output = run(folder.path(), &["inspect", "plain.kasset", "--json"]);
    assert_eq!(document(&output)["picture"], Value::Null);
    let output = run(folder.path(), &["inspect", "plain.kasset"]);
    assert!(!text(&output.stdout).contains("picture "));
}

#[test]
fn validate_judges_the_picture_in_place_of_those_of_its_materials() {
    let folder = folder_with_a_board();
    fs::write(
        folder.path().join("kassets.toml"),
        "[limits]\ntexture_size = 64\ndensity = [400, 1200]\n",
    )
    .unwrap();
    let messages = |script: &str| {
        let output = run(folder.path(), &["validate", script, "--json"]);
        let findings = document(&output)["models"][0]["findings"].clone();
        let findings = findings.as_array().unwrap().clone();
        let messages = findings
            .iter()
            .map(|it| it["message"].as_str().unwrap().to_owned());
        messages.collect::<Vec<_>>()
    };
    let has = |messages: &[String], what: &str| messages.iter().any(|it| it.contains(what));
    let with = messages("board.kasset");
    println!("{with:#?}");
    assert!(has(&with, "the picture is "), "{with:?}");
    assert!(!has(&with, "the texture "), "{with:?}");
    assert!(
        has(&with, "pixels by metre of the picture of \"oak\""),
        "{with:?}"
    );
    assert!(!has(&with, "\"rubber\""), "{with:?}");
    // Without it, the pictures of its materials are judged.
    let without = messages("plain.kasset");
    assert!(has(&without, "the texture "), "{without:?}");
    assert!(!has(&without, "the picture is "), "{without:?}");
}

#[test]
fn the_settings_have_one_reach_and_inspect_says_it() {
    let folder = folder_with_a_board();
    let output = run(folder.path(), &["inspect", "board.kasset", "--json"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let distances = document(&output)["picture"]["distances"].clone();
    println!("{distances:#}");
    // A quarter of the density.
    assert_eq!(distances["texels_by_metre"], 25.0);
    assert_eq!(distances["not_painted"], Value::Null);
    let side = |name: &str| distances[name].as_u64().unwrap();
    let (width, height) = (side("width"), side("height"));
    assert!(width.is_power_of_two() && height.is_power_of_two());
    // 3 % of the diagonal of the board and its foot: 1 m, 0.07 m and 0.5 m.
    let diagonal = (1.0_f64 + 0.07 * 0.07 + 0.25).sqrt();
    let reach = distances["reach"].as_f64().unwrap();
    assert!((reach - 0.03 * diagonal).abs() < 1e-5, "{reach}");

    let output = run(folder.path(), &["inspect", "board.kasset"]);
    let said = text(&output.stdout);
    let line = format!("distances  {width} × {height} texels at 25 by metre, a reach of 3.4 cm");
    assert!(said.contains(&line), "{said}");
}

#[test]
fn a_file_placed_by_a_script_has_no_picture() {
    let folder = folder_with_a_board();
    let at = |name: &str| folder.path().join(name);
    let chair = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/demo/chair.glb");
    fs::copy(chair, at("chair.glb")).unwrap();
    let room = "local chair = ka.file('./chair.glb')\n\
                return ka.model({ version = 1, picture = { density = 100 }, make = function()\n\
                \treturn ka.part('room', { chair:make(), ka.box(1, 0.1, 1) })\n\
                end })\n";
    fs::write(at("room.kasset"), room).unwrap();
    let why = "the script as written: chair.glb is placed with ka.file: \
               one picture takes only what a script made, in metres";

    let output = run(folder.path(), &["inspect", "room.kasset", "--json"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let picture = document(&output)["picture"].clone();
    assert_eq!(picture["not_laid"], why, "{picture:#}");
    assert_eq!(picture["distances"], Value::Null);
    assert_eq!(picture["width"], Value::Null);

    let output = run(folder.path(), &["validate", "room.kasset", "--json"]);
    let findings = document(&output)["models"][0]["findings"].clone();
    let said = format!("the picture is not laid: {why}");
    let findings = findings.as_array().unwrap();
    assert!(
        findings.iter().any(|it| it["message"] == said.as_str()),
        "{findings:#?}"
    );
}

/// A crate whose lid, wider than it, is one of the settings that share its picture.
const CRATE: &str = r##"
local oak = ka.material("oak", { texture = { color = "./oak.png" } })
return ka.model({
	version = 1,
	settings = {
		ka.switch("lid", false),
		ka.length("width", 0.5, { min = 0.3, max = 1 }),
	},
	picture = { density = 100, settings = { { lid = true } } },
	make = function(s)
		local shapes = { ka.box(s.width, 0.4, 0.4):paint(oak) }
		if s.lid then
			shapes[2] = ka.box(1.2, 0.02, 1.2):move(0, 0.21, 0):paint(oak)
		end
		return ka.part("crate", shapes)
	end,
})
"##;

#[test]
fn a_setting_out_of_the_list_has_a_picture_of_its_own() {
    let folder = folder_with_a_board();
    fs::write(folder.path().join("crate.kasset"), CRATE).unwrap();
    let inspect = |set: &[&str], json: bool| {
        let mut args = vec!["inspect", "crate.kasset"];
        args.extend(set.iter().flat_map(|it| ["--set", *it]));
        if json {
            args.push("--json");
        }
        let output = run(folder.path(), &args);
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        output
    };
    let picture = |set: &[&str]| document(&inspect(set, true))["picture"].clone();
    let (written, lid, wide) = (
        picture(&[]),
        picture(&["lid=true"]),
        picture(&["width=0.6"]),
    );
    println!("{written:#}\n{wide:#}");
    assert_eq!(
        (&written["shared"], &lid["shared"]),
        (&json!(true), &json!(true))
    );
    assert_eq!(wide["shared"], json!(false));
    for key in ["width", "height", "islands"] {
        assert_eq!(lid[key], written[key], "{key}");
    }
    assert_ne!(wide["islands"], written["islands"]);
    let own = "crate (width=0.6) is not among picture.settings: it has a picture of its own";
    let said = text(&inspect(&["width=0.6"], false).stdout);
    assert!(said.contains(own), "{said}");
    let said = text(&inspect(&["lid=true"], false).stdout);
    assert!(!said.contains("is not among"), "{said}");
}

/// A cube whose side is a setting, and a picture it shares with a larger one.
const CUBE: &str = r##"
local oak = ka.material("oak", { texture = { color = "./oak.png" } })
return ka.model({
	version = 1,
	settings = { ka.length("side", 0.4, { min = 0.2, max = 1 }) },
	picture = { density = 100, settings = { { side = 0.8 } } },
	make = function(s)
		return ka.part("cube", { ka.box(s.side, s.side, s.side):paint(oak) })
	end,
})
"##;

#[test]
fn inspect_gives_the_reach_of_the_largest_setting_of_the_list() {
    let folder = folder_with_a_board();
    fs::write(folder.path().join("cube.kasset"), CUBE).unwrap();
    let picture = |set: &[&str]| {
        let mut args = vec!["inspect", "cube.kasset", "--json"];
        args.extend(set.iter().flat_map(|it| ["--set", *it]));
        let output = run(folder.path(), &args);
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        document(&output)["picture"].clone()
    };
    // 3 % of the diagonal of a cube.
    let reach = |side: f64| 0.03 * side * 3.0_f64.sqrt();
    let said = |picture: &Value, name: &str| picture["distances"][name].clone();
    let (small, large) = (picture(&[]), picture(&["side=0.8"]));
    println!("{small:#}\n{large:#}");
    // The small one is painted with the reach of the large one, and in its picture.
    for picture in [&small, &large] {
        let found = said(picture, "reach").as_f64().unwrap();
        assert!((found - reach(0.8)).abs() < 1e-5, "{found}");
    }
    for name in ["width", "height"] {
        assert_eq!(said(&small, name), said(&large, name), "{name}");
    }
    // One that is not among them has a picture of its own, and a reach of its own.
    let own = picture(&["side=0.6"]);
    assert_eq!(own["shared"], json!(false));
    let found = said(&own, "reach").as_f64().unwrap();
    assert!((found - reach(0.6)).abs() < 1e-5, "{found}");
}

#[test]
fn a_file_placed_in_one_of_the_settings_refuses_the_picture() {
    let folder = folder_with_a_board();
    let at = |name: &str| folder.path().join(name);
    let chair = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/demo/chair.glb");
    fs::copy(chair, at("chair.glb")).unwrap();
    let room = "local chair = ka.file('./chair.glb')\n\
                return ka.model({ version = 1, settings = { ka.switch('chair', false) },\n\
                picture = { density = 100, settings = { { chair = true } } }, make = function(s)\n\
                \tlocal things = { ka.box(1, 0.1, 1) }\n\
                \tif s.chair then things[2] = chair:make() end\n\
                \treturn ka.part('room', things)\n\
                end })\n";
    fs::write(at("room.kasset"), room).unwrap();
    let why = "picture.settings (chair=true): chair.glb is placed with ka.file: \
               one picture takes only what a script made, in metres";

    // The whole picture is refused, whichever of the settings is shown.
    for set in [&[][..], &["--set", "chair=true"]] {
        let mut args = vec!["inspect", "room.kasset", "--json"];
        args.extend(set);
        let output = run(folder.path(), &args);
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        let picture = document(&output)["picture"].clone();
        assert_eq!(picture["not_laid"], why, "{picture:#}");
        assert_eq!(picture["distances"], Value::Null);
        assert_eq!(picture["width"], Value::Null);
    }

    // `ka validate` says it once, though it tries the switch both ways.
    let output = run(folder.path(), &["validate", "room.kasset", "--json"]);
    let findings = document(&output)["models"][0]["findings"].clone();
    let said = format!("the picture is not laid: {why}");
    let found = findings.as_array().unwrap().iter();
    let found = found.filter(|it| {
        it["message"]
            .as_str()
            .is_some_and(|it| it.contains("not laid"))
    });
    let found: Vec<&Value> = found.collect();
    assert_eq!(found.len(), 1, "{findings:#?}");
    assert_eq!(found[0]["message"], said.as_str());
}
