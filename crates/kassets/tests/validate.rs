//! `ka validate`, through the real binary, on folders written here.

mod common;

use std::fs;
use std::io::Read;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;
use std::process::Stdio;

use kassets_core::Folder;
use kassets_core::changes::{Changes, Said, Settings, Target, Tint};
use kassets_core::variants::Variants;
use serde_json::{Value, json};
use tempfile::TempDir;

use common::{TRIANGLE, command, demo, document, gltf, run, text};

/// Three times the normal of the triangle, towards +Z.
const NORMALS: &str =
    "data:application/octet-stream;base64,AAAAAAAAAAAAAIA/AAAAAAAAAAAAAIA/AAAAAAAAAAAAAIA/";

/// The triangle with its normals, without which a model has a warning, and whatever else.
fn with_normals(more: Value) -> String {
    let mut all = json!({
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0, "NORMAL": 1}}]}],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3"},
            {"bufferView": 1, "componentType": 5126, "count": 3, "type": "VEC3"},
        ],
        "bufferViews": [{"buffer": 0, "byteLength": 36}, {"buffer": 1, "byteLength": 36}],
        "buffers": [{"byteLength": 36, "uri": TRIANGLE}, {"byteLength": 36, "uri": NORMALS}],
    });
    for (key, value) in more.as_object().unwrap() {
        all[key] = value.clone();
    }
    gltf(json!([{"name": "thing", "mesh": 0}]), all)
}

/// A model that is right.
fn right() -> String {
    with_normals(json!({}))
}

/// A model whose one picture is missing: a warning.
fn warned() -> String {
    with_normals(json!({"images": [{"uri": "gone.png"}]}))
}

/// A model with a node that names a mesh it does not have: an error.
fn broken() -> String {
    gltf(json!([{"mesh": 7}]), json!({}))
}

fn folder(files: &[(&str, String)]) -> TempDir {
    let folder = TempDir::new().unwrap();
    for (name, content) in files {
        let path = folder.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    folder
}

fn names(found: &Value) -> Vec<&str> {
    let models = found["models"].as_array().unwrap().iter();
    models.map(|m| m["model"].as_str().unwrap()).collect()
}

#[test]
fn a_folder_with_one_broken_model_exits_1_and_names_it() {
    let folder = folder(&[
        ("a.gltf", right()),
        ("b/broken.gltf", broken()),
        ("c.gltf", warned()),
        ("d.gltf", right()),
        ("notes.txt", "not a model".into()),
    ]);
    // What a model is made of is not there: an error of that model, not of the run.
    let cut = json!({"buffers": [{"byteLength": 36, "uri": "gone.bin"}]});
    let cut = gltf(json!([{"mesh": 0}]), cut);
    fs::write(folder.path().join("cut.gltf"), cut).unwrap();

    let output = run(folder.path(), &["validate", ".", "--json"]);
    assert_eq!(output.status.code(), Some(1), "{}", text(&output.stderr));
    let found = document(&output);
    assert_eq!(found["error"], Value::Null);
    assert_eq!(found["complete"], true);
    let all = ["a.gltf", "b/broken.gltf", "c.gltf", "cut.gltf", "d.gltf"];
    assert_eq!(names(&found), all);
    let broken = &found["models"][1];
    assert_eq!(broken["error"]["kind"], "damaged");
    assert_eq!(broken["error"]["file"], "./b/broken.gltf");
    assert_eq!(broken["error"]["place"], "nodes[0]");
    assert_eq!(broken["findings"], json!([]));
    assert_eq!(found["models"][0]["error"], Value::Null);
    assert_eq!(found["models"][2]["findings"][0]["kind"], "not_found");
    assert_eq!(found["models"][3]["error"]["kind"], "unreadable");
    let counts = json!({"models": 5, "errors": 2, "warnings": 1, "right": 2});
    assert_eq!(found["counts"], counts);
    let said = text(&output.stderr);
    assert!(
        said.contains("error: ./b/broken.gltf: nodes[0]: "),
        "{said}"
    );
    assert!(said.contains("warning: ./c.gltf: images[0]: "), "{said}");

    let output = run(folder.path(), &["validate", "."]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stderr.is_empty(), "{}", text(&output.stderr));
    let report = text(&output.stdout);
    let starts: Vec<_> = report.lines().filter(|l| !l.starts_with(' ')).collect();
    assert_eq!(
        starts,
        [
            "error: b/broken.gltf",
            "error: cut.gltf",
            "warning: c.gltf",
            "",
            "5 models: 2 with errors, 1 with warnings, 2 right",
        ],
        "{report}"
    );
    assert!(report.contains("\n  nodes[0]: "), "{report}");
}

#[test]
fn warnings_alone_exit_0() {
    let folder = folder(&[("a.gltf", right()), ("b.gltf", warned())]);
    let output = run(folder.path(), &["validate", ".", "--json"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let counts = json!({"models": 2, "errors": 0, "warnings": 1, "right": 1});
    assert_eq!(document(&output)["counts"], counts);

    let output = run(&demo(), &["validate", "."]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let report = text(&output.stdout);
    // Nobody trusted the demo: its scripts are said, and are no warning.
    let (not_run, counts) = report.split_once("\n\n").unwrap();
    assert!(not_run.starts_with("not run: 7 scripts, "), "{report}");
    assert_eq!(not_run.lines().count(), 1, "{report}");
    assert_eq!(
        counts,
        "4 models: 0 with errors, 0 with warnings, 4 right\n"
    );
}

#[test]
fn the_same_folder_gives_the_same_report() {
    // Written in another order than the one of the paths.
    let files = [
        ("z.gltf", warned()),
        ("m/deep/b.gltf", broken()),
        ("m/a.gltf", warned()),
        ("m.gltf", right()),
        ("a.gltf", broken()),
    ];
    let folder = folder(&files);
    for args in [&["validate", "."][..], &["validate", ".", "--json"]] {
        let (one, other) = (run(folder.path(), args), run(folder.path(), args));
        assert_eq!(one.stdout, other.stdout, "{args:?}");
        assert_eq!(one.stderr, other.stderr, "{args:?}");
    }
    let found = document(&run(folder.path(), &["validate", ".", "--json"]));
    // By the steps of the path: a folder comes before the files its name starts.
    let sorted = ["a.gltf", "m/a.gltf", "m/deep/b.gltf", "m.gltf", "z.gltf"];
    assert_eq!(names(&found), sorted);
}

#[test]
fn a_linked_folder_is_not_followed_nor_a_hidden_one_entered() {
    let around = folder(&[
        ("elsewhere/out.gltf", broken()),
        ("opened/kept/in.gltf", right()),
        ("opened/.hidden/hidden.gltf", broken()),
    ]);
    let opened = around.path().join("opened");
    symlink("../elsewhere", opened.join("away")).unwrap();
    symlink("kept", opened.join("again")).unwrap();
    symlink("kept", opened.join("folder.gltf")).unwrap();
    symlink("../elsewhere/out.gltf", opened.join("out.gltf")).unwrap();

    let output = run(&opened, &["validate", ".", "--json"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert_eq!(names(&document(&output)), ["kept/in.gltf"]);
}

#[test]
fn a_folder_that_cannot_be_read_is_said() {
    let folder = folder(&[("a.gltf", right()), ("locked/b.gltf", right())]);
    let locked = folder.path().join("locked");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    // Root reads it all the same: there is then nothing to see here.
    if fs::read_dir(&locked).is_err() {
        let output = run(folder.path(), &["validate", ".", "--json"]);
        assert_eq!(output.status.code(), Some(0));
        let found = document(&output);
        assert_eq!(found["complete"], false);
        assert!(text(&output.stderr).contains("warning: locked: "));
        let report = text(&run(folder.path(), &["validate", "."]).stdout);
        assert!(report.contains("not seen: locked: "), "{report}");

        let output = run(folder.path(), &["validate", "locked"]);
        assert_eq!(output.status.code(), Some(3));
    }
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();
}

#[test]
fn a_model_alone_is_checked_alone() {
    let folder = folder(&[("a.gltf", broken()), ("b.gltf", warned())]);

    let output = run(folder.path(), &["validate", "b.gltf", "--json"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert_eq!(names(&document(&output)), ["b.gltf"]);

    let output = run(folder.path(), &["validate", "a.gltf"]);
    assert_eq!(output.status.code(), Some(1));
    let report = text(&output.stdout);
    assert!(
        report.starts_with("error: a.gltf\n  nodes[0]: "),
        "{report}"
    );
    assert!(report.ends_with("1 model: 1 with errors, 0 with warnings, 0 right\n"));
}

#[test]
fn an_animation_without_a_mesh_is_a_calm_warning() {
    let gltf =
        json!({"asset": {"version": "2.0"}, "animations": [{"channels": [], "samplers": []}]});
    // A text file states its version in its first line.
    let fbx = "; FBX 7.4.0 project file\n\
        FBXHeaderExtension:  {\n\tFBXHeaderVersion: 1003\n\tFBXVersion: 7400\n}\n\
        Objects:  {\n\tAnimationStack: 100, \"AnimStack::walk\", \"\" {\n\t}\n\
        \tAnimationCurve: 200, \"AnimCurve::\", \"\" {\n\t}\n}\n\
        Connections:  {\n}\n";
    let folder = folder(&[("walk.gltf", gltf.to_string()), ("run.fbx", fbx.into())]);

    let output = run(folder.path(), &["validate", "."]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let expected = "warning: 2 models hold an animation and no mesh\n\n\
        2 models: 0 with errors, 2 with warnings, 0 right\n";
    assert_eq!(text(&output.stdout), expected);

    let found = document(&run(folder.path(), &["validate", ".", "--json"]));
    for model in found["models"].as_array().unwrap() {
        let findings = model["findings"].as_array().unwrap();
        assert!(findings.iter().any(|f| f["kind"] == "animation_only"));
        assert!(!findings.iter().any(|f| f["kind"] == "nothing_shown"));
        // As every exported animation has: the line above must still gather them.
        assert!(findings.iter().any(|f| f["place"] == "animations"));
    }
}

#[test]
fn a_folder_without_a_model_exits_0_and_says_so() {
    let folder = TempDir::new().unwrap();
    let output = run(folder.path(), &["validate", "."]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert_eq!(text(&output.stdout), "no model in the folder\n");

    let found = document(&run(folder.path(), &["validate", ".", "--json"]));
    assert_eq!(found["models"], json!([]));
    assert_eq!(found["counts"]["models"], 0);
}

#[test]
fn a_path_that_cannot_be_read_exits_3() {
    let folder = TempDir::new().unwrap();
    let output = run(folder.path(), &["validate", "nothing", "--json"]);
    assert_eq!(output.status.code(), Some(3));
    let found = document(&output);
    assert_eq!(found["error"]["kind"], "unreadable");
    assert_eq!(found["error"]["file"], "nothing");

    let output = run(folder.path(), &["validate", ".", "--folder", ".", "--json"]);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(document(&output)["error"]["kind"], "usage");
}

#[test]
fn validate_into_a_closed_pipe_keeps_its_code() {
    let folder = TempDir::new().unwrap();
    // Far more text than a pipe holds, the error among the last.
    let name = "a_model_whose_name_is_long_enough_to_fill_the_pipe".repeat(3);
    for index in 0..600 {
        let path = folder.path().join(format!("{index:03}_{name}.gltf"));
        fs::write(path, broken()).unwrap();
    }
    for args in [&["validate", "."][..], &["validate", ".", "--json"]] {
        let home = TempDir::new().unwrap();
        let binary = Path::new(env!("CARGO_BIN_EXE_kassets"));
        let mut child = command(binary, folder.path(), &home)
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut out = child.stdout.take().unwrap();
        // Under JSON the errors are said as they come, and nothing reads them yet.
        let mut first = [0; 16];
        let reader = std::thread::spawn(move || {
            let read = out.read_exact(&mut first);
            drop(out);
            read
        });
        let output = child.wait_with_output().unwrap();
        reader.join().unwrap().unwrap();
        assert_eq!(output.status.code(), Some(1), "{args:?}");
        let said = text(&output.stderr);
        assert!(said.lines().all(|l| l.starts_with("error: ./")), "{said}");
    }
}

#[test]
fn a_small_folder_reads_at_once() {
    let folder = folder(&[
        ("a.gltf", right()),
        ("b.gltf", broken()),
        ("c.gltf", warned()),
    ]);
    let output = run(folder.path(), &["validate", "."]);
    let expected = "\
error: b.gltf
  nodes[0]: it uses meshes[7], which does not exist
warning: c.gltf
  images[0]: the texture \"gone.png\" is left out: the file is not found

3 models: 1 with errors, 1 with warnings, 1 right
";
    assert_eq!(text(&output.stdout), expected);
}

/// Crates whose two shapes flicker, more of them than all the lines of a model, and steps in more pieces than are
/// made.
const FLICKERS: &str = "\
local red = ka.material('red', { tint = '#a03028' })
local blue = ka.material('blue', { tint = '#2840a0' })
local stone = ka.matter('stone', { pieces = 0.01 })
return ka.model({ version = 1, make = function()
	local all = {}
	for at = 1, 45 do
		local one = ka.box(1, 1, 1)
		all[at] = ka.part('crate_' .. at, { one:paint(red), one:paint(blue) }):move(at * 2, 0, 0)
	end
	all[46] = ka.part('steps', { ka.box(1, 0.2, 1), ka.box(0.8, 0.2, 0.5):move(0, 0.2, 0) }, { matter = stone })
		:move(0, 0, 5)
	return ka.part('yard', all)
end })
";

#[test]
fn each_kind_of_finding_has_its_own_lines() {
    let folder = folder(&[
        ("yard.kasset", FLICKERS.into()),
        ("kassets.toml", "[modules]\ndestruction = true\n".into()),
    ]);
    let output = run(folder.path(), &["validate", "yard.kasset"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let report = text(&output.stdout);
    let lines: Vec<&str> = report.lines().filter(|it| it.starts_with("  ")).collect();
    let [flickers @ .., more, steps] = &lines[..] else {
        panic!("{report}");
    };
    assert_eq!(flickers.len(), 5, "{report}");
    assert!(
        flickers.iter().all(|it| it.contains("share a plane")),
        "{report}"
    );
    let left = "40 more places have two faces in one plane: they flicker";
    assert_eq!(*more, format!("  … {left} (all listed with --json)"));
    let start = "  yard/steps: it cannot be broken into pieces: ";
    assert!(steps.starts_with(start), "{report}");

    // The error output has the same cut, and the document has them all.
    let output = run(folder.path(), &["validate", "yard.kasset", "--json"]);
    let said = text(&output.stderr);
    assert_eq!(said.lines().count(), 7, "{said}");
    let more = format!("\nwarning: yard.kasset: {left} (all in the JSON)\n");
    assert!(said.contains(&more), "{said}");
    let found = document(&output);
    let findings = found["models"][0]["findings"].as_array().unwrap();
    assert_eq!(findings.len(), 46, "{said}");
}

#[test]
fn an_error_is_told_from_a_warning_in_text() {
    let folder = folder(&[
        ("both.gltf", warned()),
        ("kassets.toml", "[limits]\nparts = 0\n".into()),
    ]);
    let lines = || {
        let report = text(&run(folder.path(), &["validate", "both.gltf"]).stdout);
        let lines: Vec<String> = report.lines().take(3).map(str::to_owned).collect();
        println!("{report}");
        lines
    };
    let both = lines();
    assert_eq!(both[0], "error: both.gltf");
    assert!(both[1].starts_with("  error: kassets.toml:2: "), "{both:?}");
    assert!(both[2].starts_with("  warning: images[0]: "), "{both:?}");

    // With warnings only, the head says it.
    fs::remove_file(folder.path().join("kassets.toml")).unwrap();
    let warned = lines();
    assert_eq!(warned[0], "warning: both.gltf");
    assert!(warned[1].starts_with("  images[0]: "), "{warned:?}");
}

/// A change of each of these places.
fn tinted<const N: usize>(targets: [Target; N]) -> Changes {
    let mut changes = Changes::default();
    for target in targets {
        let settings = Settings {
            tint: Some(Said::To(Tint([1, 2, 3]))),
            ..Settings::default()
        };
        changes.put(target, settings);
    }
    changes
}

/// The variants of the project at `root`, which is made one.
fn variants_of(root: &Path) -> Variants {
    fs::create_dir_all(root.join("kassets/variants")).unwrap();
    Variants::of(&Folder::open(root).unwrap()).unwrap()
}

fn part_gone(model: &Value) -> Vec<&Value> {
    let findings = model["findings"].as_array().unwrap().iter();
    findings.filter(|f| f["kind"] == "part_gone").collect()
}

#[test]
fn validate_says_the_parts_a_variant_lost() {
    let folder = folder(&[("seats/chair.gltf", right()), ("seats/stool.gltf", right())]);
    let root = fs::canonicalize(folder.path()).unwrap();
    let variants = variants_of(&root);
    let chair = root.join("seats/chair.gltf");
    let left = Target::Object("thing_left".into());
    let old = tinted([Target::Model, left.clone()]);
    variants.keep(&chair, "Old", &old).unwrap();
    variants
        .keep(&chair, "Blue", &tinted([Target::Model]))
        .unwrap();

    let output = run(&root, &["validate", ".", "--json"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let found = document(&output);
    let counts = json!({"models": 2, "errors": 0, "warnings": 1, "right": 1});
    assert_eq!(found["counts"], counts, "{found}");
    let gone = part_gone(&found["models"][0]);
    let message = "in the variant `Old`, the model does not have it any more: \
        what is set on it is not drawn. It may be object `thing`";
    let expected = json!({
        "kind": "part_gone",
        "place": "object `thing_left`",
        "message": message,
        "count": 1,
        "object": "thing_left",
        "material": null,
        "limit": null,
        "conflict": null,
    });
    assert_eq!(gone, [&expected], "{found}");
    assert_eq!(found["unread_variants"], json!([]));
    assert_eq!(found["without_model"], json!([]));
    let said = text(&output.stderr);
    assert!(
        said.contains("warning: ./seats/chair.gltf: object `thing_left`: "),
        "{said}"
    );

    // From a folder under the root of the project, and for the model alone.
    for args in [
        &["validate", "seats", "--json"][..],
        &["validate", "seats/chair.gltf", "--json"],
    ] {
        let found = document(&run(&root, args));
        assert_eq!(part_gone(&found["models"][0]).len(), 1, "{args:?}: {found}");
    }
    let report = text(&run(&root, &["validate", "."]).stdout);
    assert!(
        report.contains("warning: seats/chair.gltf\n  object `thing_left`: "),
        "{report}"
    );

    // Very many of them: the text is cut, and the JSON has them all.
    let mut many = Changes::default();
    for index in 0..100 {
        let settings = Settings {
            tint: Some(Said::To(Tint([1, 2, 3]))),
            ..Settings::default()
        };
        many.put(Target::Material(format!("lost_{index:03}")), settings);
    }
    variants.keep(&chair, "Many", &many).unwrap();
    let output = run(&root, &["validate", "."]);
    let report = text(&output.stdout);
    let lines = report
        .lines()
        .filter(|l| l.contains("the model does not have it"));
    assert_eq!(lines.count(), 5, "{report}");
    let more = "  … 96 more parts are not in the model any more: what is set on them is not drawn \
                (all listed with --json)\n";
    assert!(report.contains(more), "{report}");
    let found = document(&run(&root, &["validate", ".", "--json"]));
    assert_eq!(part_gone(&found["models"][0]).len(), 101, "{found}");
}

#[test]
fn a_key_that_is_not_known_in_a_variant_is_a_warning_with_its_line() {
    let blue = "\
version = 1
name = \"Blue\"
model = \"chair.gltf\"

[[change]]
on = \"model\"
tinte = \"#00ff00\"
texture = { colour = \"blue.png\" }

[[change.layer]]
id = 1
name = \"Dust\"
strengh = 0.5
";
    let folder = folder(&[("chair.gltf", right())]);
    let root = fs::canonicalize(folder.path()).unwrap();
    variants_of(&root);
    fs::write(root.join("kassets/variants/blue.toml"), blue).unwrap();
    let output = run(&root, &["validate", ".", "--json"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let found = document(&output);
    let findings = found["models"][0]["findings"].as_array().unwrap().iter();
    let said: Vec<[&str; 3]> = findings
        .map(|it| ["kind", "place", "message"].map(|key| it[key].as_str().unwrap()))
        .collect();
    let expected = [
        (7, "\"tinte\" is not a setting of a change"),
        (8, "\"colour\" is not a picture of a texture"),
        (13, "\"strengh\" is not a setting of a layer"),
    ]
    .map(|(line, what)| {
        (
            format!("kassets/variants/blue.toml:{line}"),
            format!("{what}, so it is kept and changes nothing"),
        )
    });
    let expected: Vec<[&str; 3]> = expected
        .iter()
        .map(|(place, what)| ["unknown_key", place.as_str(), what.as_str()])
        .collect();
    assert_eq!(said, expected);
}

#[test]
fn a_pattern_without_a_texture_is_said() {
    let script = "return ka.model({ version = 1, make = function()
	return ka.part('thing', { ka.box(1, 0.4, 0.7) })
end })
";
    let folder = folder(&[("crate.gltf", right()), ("crate.kasset", script.to_owned())]);
    let root = fs::canonicalize(folder.path()).unwrap();
    let kept = root.join("kassets/variants/large.toml");
    fs::create_dir_all(kept.parent().unwrap()).unwrap();
    let texture = "texture = { color = \"brick.png\" }";
    let of_model = "[[change]]\non = \"model\"\npattern = 0.8\n";
    let of_object = "[[change]]\non = { object = \"thing\" }\n";
    for model in ["crate.gltf", "crate.kasset"] {
        let keep = |changes: &str| {
            let head = format!("version = 1\nname = \"Large\"\nmodel = \"{model}\"\n\n");
            fs::write(&kept, head + changes).unwrap();
        };
        let findings = || {
            let output = run(&root, &["validate", model, "--json"]);
            assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
            document(&output)["models"][0]["findings"].clone()
        };
        let listed = || document(&run(&root, &["inspect", model, "--json"]))["variants"][0].clone();

        keep(of_model);
        let found = findings();
        assert_eq!(found.as_array().unwrap().len(), 1, "{found:#}");
        assert_eq!(found[0]["kind"], "pattern_alone");
        assert_eq!(found[0]["place"], "the model");
        let message = found[0]["message"].as_str().unwrap();
        assert!(message.contains("in the variant `Large`"), "{message}");
        assert!(message.contains("write the texture beside it"), "{message}");
        let there = json!([{"object": null, "material": null}]);
        assert_eq!(listed()["patterns_alone"], there);
        let shown = text(&run(&root, &["inspect", model]).stdout);
        assert!(
            shown.contains("1 change; 1 pattern that changes nothing"),
            "{shown}"
        );
        assert!(
            shown.contains("    the model: `pattern` changes nothing"),
            "{shown}"
        );

        // Its texture is that of the place, or of another one that is worn there. As opened asks for nothing.
        for changes in [
            format!("{of_model}{texture}\n"),
            format!("{of_model}\n{of_object}{texture}\n"),
            format!("{of_object}pattern = \"as opened\"\n"),
        ] {
            keep(&changes);
            assert_eq!(findings(), json!([]), "{changes}");
            assert_eq!(listed()["patterns_alone"], json!([]), "{changes}");
        }
    }
}

#[test]
fn a_variant_that_is_not_understood_is_said_once() {
    let folder = folder(&[("a.gltf", right()), ("b.gltf", right())]);
    let root = fs::canonicalize(folder.path()).unwrap();
    variants_of(&root);
    let damaged = root.join("kassets/variants/broken.toml");
    fs::write(&damaged, "<<<<<<< HEAD\n").unwrap();
    // Its first lines are right: it is found only when the model is checked.
    let late = "name = \"Late\"\nmodel = \"a.gltf\"\n";
    let more = format!("#{}\n", "x".repeat(70_000));
    let late = format!("{late}{more}<<<<<<< HEAD\n");
    fs::write(root.join("kassets/variants/late.toml"), late).unwrap();

    for (args, files) in [
        (&["validate", "."][..], 2),
        (&["validate", "a.gltf"], 2),
        // The one of another model is not opened.
        (&["validate", "b.gltf"], 1),
    ] {
        let output = run(&root, args);
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        let report = text(&output.stdout);
        let broken = report.matches("kassets/variants/broken.toml").count();
        assert_eq!(broken, 1, "{args:?}: {report}");
        assert_eq!(report.matches(".toml").count(), files, "{args:?}: {report}");

        let output = run(&root, &[args, &["--json"]].concat());
        let found = document(&output);
        let unread = found["unread_variants"].as_array().unwrap();
        assert_eq!(unread.len(), files, "{args:?}: {found}");
        assert_eq!(unread[0]["file"], "kassets/variants/broken.toml");
        let said = text(&output.stderr);
        assert_eq!(said.matches("broken.toml").count(), 1, "{said}");
    }
}

#[test]
fn a_variant_whose_model_is_gone_is_said() {
    let folder = folder(&[("seats/chair.gltf", right()), ("lamps/lamp.gltf", right())]);
    let root = fs::canonicalize(folder.path()).unwrap();
    let variants = variants_of(&root);
    let chair = root.join("seats/chair.gltf");
    let kept = variants
        .keep(&chair, "Old", &tinted([Target::Model]))
        .unwrap();
    fs::remove_file(&chair).unwrap();
    let file = format!("kassets/variants/{}.toml", kept.file);

    for (opened, model) in [(".", "seats/chair.gltf"), ("seats", "chair.gltf")] {
        let output = run(&root, &["validate", opened, "--json"]);
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        let found = document(&output);
        let gone =
            json!([{"of": "variant", "name": "Old", "file": file, "model": model, "beside": null}]);
        assert_eq!(found["without_model"], gone, "{found}");
        // It is not a model: nothing is counted for it.
        assert_eq!(found["counts"]["warnings"], 0, "{found}");
        let said = text(&output.stderr);
        assert!(said.contains(&file), "{said}");

        let report = text(&run(&root, &["validate", opened]).stdout);
        let line = format!(
            "warning: {file}: the variant `Old` names a model that is not there: {model}\n"
        );
        assert!(report.contains(&line), "{report}");
    }

    // What is checked does not hold its model.
    for args in [
        &["validate", "lamps", "--json"][..],
        &["validate", "lamps/lamp.gltf", "--json"],
    ] {
        let output = run(&root, args);
        let found = document(&output);
        assert_eq!(found["without_model"], json!([]), "{args:?}: {found}");
        assert!(output.stderr.is_empty(), "{}", text(&output.stderr));
    }
}

/// A picture of 4 by 4 pixels, whose alpha, when it has one, makes a hole of one column in two.
fn picture(path: &Path, color: png::ColorType) {
    let file = fs::File::create(path).unwrap();
    let mut picture = png::Encoder::new(file, 4, 4);
    picture.set_color(color);
    let mut picture = picture.write_header().unwrap();
    let pixels: Vec<u8> = match color {
        png::ColorType::Rgba => (0..16)
            .flat_map(|at| [90, 120, 60, if at % 2 == 0 { 0 } else { 255 }])
            .collect(),
        _ => [90, 120, 60].repeat(16),
    };
    picture.write_image_data(&pixels).unwrap();
}

#[test]
fn a_cutout_of_a_picture_without_holes_is_said() {
    let findings = |file: &str| -> Vec<Value> {
        let script = format!(
            "local mesh = ka.material('mesh', {{ texture = {{ color = './{file}' }}, cutout = 0.5 }})\n\
             return ka.model({{ version = 1, make = function()\n\
             return ka.part('a', {{ ka.box(1, 1, 1):paint(mesh) }}) end }})\n"
        );
        let folder = TempDir::new().unwrap();
        picture(&folder.path().join("solid.png"), png::ColorType::Rgb);
        picture(&folder.path().join("holed.png"), png::ColorType::Rgba);
        fs::write(folder.path().join("mesh.kasset"), script).unwrap();
        let output = run(folder.path(), &["validate", "mesh.kasset", "--json"]);
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        let found = document(&output);
        println!("{found:#}");
        found["models"][0]["findings"].as_array().unwrap().clone()
    };
    let found = findings("solid.png");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0]["kind"], "cuts_nothing");
    assert_eq!(found[0]["material"], "mesh");
    let what = found[0]["message"].as_str().unwrap();
    assert!(what.contains("\"mesh\""), "{what}");

    assert_eq!(findings("holed.png"), Vec::<Value>::new());
}
