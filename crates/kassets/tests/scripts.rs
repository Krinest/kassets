//! The commands on the model of a script, through the real binary: the demo chair, and small scripts
//! written here.

mod common;
// The comparison of the renderer's tests, and the pictures they keep.
#[path = "../../kassets-render/tests/images/compare.rs"]
#[allow(dead_code)]
mod compare;

use std::fs::{self, Permissions};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Output;

use kassets_core::changes::{Changes, Choices, Given, Said, Settings, Target, Tint};
use kassets_core::trials::Trials;
use kassets_core::variants::Variants;
use kassets_core::{Folder, state};
use serde_json::{Value, json};
use tempfile::TempDir;

use common::{command, demo, document, gltf, run, text};

/// A bench whose arms go away, and whose settings are of every kind.
const BENCH: &str = r##"local wood = ka.material("wood", { tint = "#cdb48a" })

return ka.model({
	version = 1,
	settings = {
		ka.length("width", 1.2, { min = 0.6, max = 2, group = "Seat", note = "From arm to arm" }),
		ka.angle("lean", 5, { min = 0, max = 20, group = "Seat" }),
		ka.number("share", 0.5, { min = 0.1, max = 1 }),
		ka.whole("boards", 4, { min = 2 }),
		ka.switch("arms", true),
		ka.length("arm_height", 0.2, { min = 0.1, max = 0.3 }),
		ka.choice("base", "2", { "2", "true", "block" }),
	},
	make = function(s)
		local things = { ka.part("seat", { ka.box(s.width, 0.04 * s.share, 0.4):paint(wood) }) }
		if s.arms then
			table.insert(things, ka.part("arm", { ka.box(0.05, s.arm_height, 0.4):paint(wood) }))
		end
		local _ = s.lean + s.boards
		table.insert(things, ka.part("base_" .. s.base, { ka.box(0.1, 0.4, 0.1):paint(wood) }))
		return ka.part("bench", things)
	end,
})
"##;

/// A script whose `make` is written, over one setting: `width`, from 0.4 to 0.7.
fn with_make(make: &str) -> String {
    format!(
        "return ka.model({{ version = 1,\nsettings = {{ ka.length('width', 0.5, {{ min = 0.4, max = 0.7 }}) }},\nmake = function(s)\n{make}\nend }})\n"
    )
}

/// One that is right.
fn right() -> String {
    with_make("return ka.part('thing', { ka.box(s.width, 1, 1) })")
}

fn project(files: &[(&str, &str)]) -> TempDir {
    let project = TempDir::new().unwrap();
    for (name, content) in files {
        let path = project.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    project
}

/// The scripts of the documents, beside the textures of the demo.
fn workshop() -> TempDir {
    let project = TempDir::new().unwrap();
    let copy = |from: &Path, to: &Path| {
        fs::create_dir_all(to).unwrap();
        for file in fs::read_dir(from).unwrap() {
            let file = file.unwrap();
            fs::copy(file.path(), to.join(file.file_name())).unwrap();
        }
    };
    copy(&demo().join("../../docs/scripts"), project.path());
    copy(&demo().join("textures"), &project.path().join("textures"));
    project
}

/// The command in a home that lasts.
fn run_in(home: &TempDir, from: &Path, args: &[&str]) -> Output {
    let binary = Path::new(env!("CARGO_BIN_EXE_kassets"));
    command(binary, from, home).args(args).output().unwrap()
}

#[track_caller]
fn ended(output: &Output, code: i32) {
    let said = text(&output.stderr);
    let found = text(&output.stdout);
    assert_eq!(output.status.code(), Some(code), "{said}\n{found}");
}

/// What a wrong command says, on one line.
#[track_caller]
fn refused(from: &Path, args: &[&str], code: i32) -> String {
    let output = run(from, args);
    ended(&output, code);
    let said = text(&output.stderr);
    println!("{said}");
    assert!(output.stdout.is_empty(), "{}", text(&output.stdout));
    said
}

fn keep(project: &Path, script: &str, name: &str, changes: &Changes) {
    let folder = Folder::open(project).unwrap();
    let model = folder.root().join(script);
    let variants = Variants::of(&folder).unwrap();
    variants.keep(&model, name, changes).unwrap();
}

/// Changes that hold these settings, and a tint on each of these objects.
fn changes(settings: &[(&str, Given)], tinted: &[&str]) -> Changes {
    let mut choices = Choices::default();
    for (name, value) in settings {
        choices.put(name, Some(value.clone()), &[]);
    }
    let mut changes = Changes::default();
    changes.put_choices(choices);
    for object in tinted {
        let tint = Settings {
            tint: Some(Said::To(Tint([0, 0, 220]))),
            ..Settings::default()
        };
        changes.put(Target::Object((*object).into()), tint);
    }
    changes
}

#[test]
fn render_draws_a_script_with_a_setting() {
    let project = workshop();
    let from = project.path();
    // From where the kept picture is drawn: the camera of the chair that was modelled.
    let glb = demo().join("chair.glb");
    let small = ["--size", "384x384", "--driver", "software", "--json"];
    let mut args = vec!["render", glb.to_str().unwrap(), "--output", "glb.png"];
    args.extend(small);
    let output = run(from, &args);
    ended(&output, 0);
    let camera = document(&output)["camera"].to_string();

    let draw = |output: &str, more: &[&str]| {
        let mut args = vec!["render", "chair.kasset", "--output", output];
        args.extend(["--camera", &camera]);
        args.extend(small);
        args.extend(more);
        let done = run(from, &args);
        ended(&done, 0);
        let report = document(&done);
        assert_eq!(report["findings"], json!([]));
        assert_eq!(report["drawing_findings"], json!([]));
        compare::read(&from.join(output)).unwrap()
    };
    compare::assert_looks_like_the_kept("scripted", &draw("star.png", &[]));
    let legs = draw("legs.png", &["--set", "base=legs"]);
    compare::assert_looks_like_the_kept("scripted-legs", &legs);

    // Several at once, and the name of the picture is the one of the script.
    let args = [
        "render",
        "chair.kasset",
        "--set",
        "arms=false",
        "--set",
        "width=0.62",
        "--detail",
        "light",
        "--size",
        "64x64",
        "--driver",
        "software",
    ];
    let output = run(from, &args);
    ended(&output, 0);
    assert_eq!(text(&output.stdout), "chair.png: 64 x 64\n");
}

#[test]
fn a_script_that_is_named_is_run() {
    // Its texture and the script it asks for are in the project, above its folder.
    let project = project(&[
        ("kassets.toml", ""),
        (
            "furniture/stool.kasset",
            "local feet = require('../parts/feet.kasset')\n\
             return ka.model({ version = 1, make = function()\n\
             return ka.part('stool', { feet:make({}) }) end })",
        ),
        (
            "parts/feet.kasset",
            "local wood = ka.material('wood', { texture = { color = '../woods/oak.png' } })\n\
             return ka.model({ version = 1, make = function()\n\
             return ka.part('feet', { ka.box(1, 1, 1):paint(wood) }) end })",
        ),
        ("woods/oak.png", "not read here"),
    ]);
    let home = TempDir::new().unwrap();
    let from = project.path().join("furniture");
    let inspected = run_in(&home, &from, &["inspect", "stool.kasset", "--json"]);
    ended(&inspected, 0);
    let found = document(&inspected);
    assert_eq!(found["model"], "furniture/stool.kasset");
    assert_eq!(found["parts"][1]["path"], "stool/feet");
    assert_eq!(found["textures"][0]["path"], "woods/oak.png");
    assert_eq!(found["size_m"]["height"], 1.0);

    ended(&run_in(&home, &from, &["validate", "stool.kasset"]), 0);
    // Nothing is remembered, and nothing is written.
    assert_eq!(fs::read_dir(home.path()).unwrap().count(), 0);
    assert_eq!(fs::read_dir(&from).unwrap().count(), 1);
    // Another one of the same project is not run by the way.
    let output = run_in(&home, project.path(), &["validate", ".", "--json"]);
    ended(&output, 0);
    assert_eq!(document(&output)["counts"]["models"], 0);
}

#[test]
fn a_folder_that_is_not_trusted_runs_nothing_and_says_it() {
    let glb = gltf(json!([{"name": "thing", "mesh": 0}]), json!({}));
    let project = project(&[
        ("chair.gltf", &glb),
        // It would be an error if it were run.
        (
            "tables/broken.kasset",
            "error('it runs')\nreturn ka.model({})",
        ),
        // What another script uses is no model.
        ("tables/helper.luau", "error('it runs')"),
        ("stool.kasset", &right()),
    ]);
    let (from, home) = (project.path(), TempDir::new().unwrap());
    let root = fs::canonicalize(from).unwrap();
    let root = root.to_str().unwrap();

    let output = run_in(&home, from, &["validate", "."]);
    ended(&output, 0);
    let report = text(&output.stdout);
    println!("{report}");
    assert!(!report.contains("it runs"), "{report}");
    let said = format!("not run: 2 scripts, as the project {root} is not trusted");
    assert!(report.contains(&said), "{report}");
    assert!(report.contains(&format!("`ka trust {root}`")), "{report}");
    assert!(report.contains("`--trust`"), "{report}");
    // The rest is read as before.
    assert!(report.contains("1 model: 0 with errors"), "{report}");

    let output = run_in(&home, from, &["validate", ".", "--json"]);
    ended(&output, 0);
    let found = document(&output);
    assert_eq!(found["counts"]["models"], 1);
    let not_run = json!({
        "scripts": ["stool.kasset", "tables/broken.kasset"], "project": root, "why": null,
    });
    assert_eq!(found["scripts_not_run"], not_run);
    let said = text(&output.stderr);
    assert!(
        said.contains("warning: ") && said.contains("ka trust"),
        "{said}"
    );
    assert!(!home.path().join("kassets").exists());

    // For this time only.
    let output = run_in(&home, from, &["validate", ".", "--trust", "--json"]);
    ended(&output, 1);
    let found = document(&output);
    assert_eq!(found["scripts_not_run"], Value::Null);
    let names = found["models"].as_array().unwrap().iter();
    let names: Vec<_> = names.map(|it| it["model"].as_str().unwrap()).collect();
    assert_eq!(
        names,
        ["chair.gltf", "stool.kasset", "tables/broken.kasset"]
    );
    let error = &found["models"][2]["error"];
    assert_eq!(error["file"], "./tables/broken.kasset");
    assert_eq!(
        (&error["line"], &error["message"]),
        (&json!(1), &json!("it runs"))
    );
    ended(&run_in(&home, from, &["validate", "."]), 0);

    // From now on, from a folder of the project too.
    let output = run_in(&home, from, &["trust"]);
    ended(&output, 0);
    assert!(text(&output.stdout).contains(root), "{output:?}");
    ended(&run_in(&home, from, &["validate", "."]), 1);
    let output = run_in(&home, from, &["trust", "--json"]);
    ended(&output, 0);
    let found = document(&output);
    assert_eq!(found["action"], "unchanged");
    assert_eq!(found["projects"], json!([root]));

    let output = run_in(&home, home.path(), &["trust", root, "--remove", "--json"]);
    ended(&output, 0);
    let found = document(&output);
    assert_eq!(found["action"], "removed");
    assert_eq!(found["projects"], json!([root]));
    ended(&run_in(&home, from, &["validate", "."]), 0);
    let output = run_in(&home, from, &["trust", "--remove", "--json"]);
    ended(&output, 0);
    assert_eq!(document(&output)["action"], "unchanged");
}

#[test]
fn validate_names_the_scripts_it_left_out() {
    let common = "local M = {}\n\
        function M.model(make) return ka.model({ version = 1, make = make }) end\n\
        return M\n";
    let stool = "local common = require('./common')\n\
        return common.model(function() return ka.part('stool', { ka.box(1, 1, 1) }) end)\n";
    let made = "return require('./' .. 'common').model(function() end)\n";
    let files = [
        ("common.luau", common),
        ("made.luau", made),
        ("stool.kasset", stool),
    ];
    let folder = project(&files);
    let output = run(folder.path(), &["validate", ".", "--trust", "--json"]);
    ended(&output, 0);
    let found = document(&output);
    let models = found["models"].as_array().unwrap().iter();
    let models: Vec<_> = models.map(|it| it["model"].as_str().unwrap()).collect();
    assert_eq!(models, ["stool.kasset"]);
    assert_eq!(found["helpers"], json!(["common.luau", "made.luau"]));
    assert_eq!(found["misnamed"], json!([]));
    assert_eq!(found["complete"], true);
    let output = run(folder.path(), &["validate", ".", "--trust"]);
    ended(&output, 0);
    assert_eq!(
        text(&output.stdout),
        "helpers: 2 are not checked, as a helper gives no model: common.luau, made.luau\n\
         \n1 model: 0 with errors, 0 with warnings, 1 right\n"
    );

    // Nothing runs for it.
    let output = run(folder.path(), &["validate", ".", "--json"]);
    ended(&output, 0);
    let found = document(&output);
    assert_eq!(found["helpers"], json!(["common.luau", "made.luau"]));
    assert_eq!(found["scripts_not_run"]["scripts"], json!(["stool.kasset"]));

    // Many are one line, and all of them are in the JSON.
    for rank in 0..50 {
        fs::write(folder.path().join(format!("a{rank:02}.luau")), "return 1").unwrap();
    }
    let output = run(folder.path(), &["validate", ".", "--trust"]);
    let report = text(&output.stdout);
    let helpers = report.lines().filter(|line| line.contains(".luau"));
    assert_eq!(
        Vec::from_iter(helpers),
        [
            "helpers: 52 are not checked, as a helper gives no model: a00.luau, a01.luau, \
             a02.luau, a03.luau, a04.luau and 47 more, all listed with --json"
        ]
    );
    let output = run(folder.path(), &["validate", ".", "--trust", "--json"]);
    assert_eq!(document(&output)["helpers"].as_array().unwrap().len(), 52);
}

/// Said once by the folder, and by a command that is given one: nothing reads it, nothing renames it.
#[test]
fn a_luau_that_makes_a_model_says_to_rename_it() {
    let files = [
        (
            "chair.luau",
            "return ka.model({ version = 1, make = function() end })\n",
        ),
        ("common.luau", "return { width = 1 }\n"),
        ("stool.kasset", &*right()),
    ];
    let folder = project(&files);
    let output = run(folder.path(), &["validate", ".", "--trust"]);
    ended(&output, 0);
    assert_eq!(
        text(&output.stdout),
        "warning: chair.luau makes a model, and a model is a .kasset file: rename it to chair.kasset\n\
         helpers: 1 is not checked, as a helper gives no model: common.luau\n\
         \n1 model: 0 with errors, 0 with warnings, 1 right\n"
    );
    let output = run(folder.path(), &["validate", ".", "--trust", "--json"]);
    let found = document(&output);
    let misnamed = json!([{ "file": "chair.luau", "name": "chair.kasset" }]);
    assert_eq!(found["misnamed"], misnamed);
    assert_eq!(found["helpers"], json!(["common.luau"]));
    let output = run(folder.path(), &["search", "stool"]);
    ended(&output, 0);
    let said = text(&output.stderr);
    assert!(said.contains("rename it to chair.kasset"), "{said}");

    for command in [
        &["inspect", "chair.luau"][..],
        &["inspect", "chair.luau", "--set", "width=1"],
        &["render", "chair.luau", "--output", "chair.png"],
        &["validate", "chair.luau"],
        &["export", "chair.luau"],
    ] {
        let said = refused(folder.path(), command, 2);
        assert!(
            said.contains("a model is a .kasset file: rename it to chair.kasset"),
            "{said}"
        );
    }
    assert!(!folder.path().join("chair.kasset").exists());
    // A helper is no model either, but nothing says that it was meant to be one.
    let said = refused(folder.path(), &["export", "common.luau"], 2);
    assert!(!said.contains("rename"), "{said}");

    // Three of them are named, and how many more.
    for name in ["lamp", "shelf", "table"] {
        let text = "local m = ka.model({})\nreturn ka.model({})";
        fs::write(folder.path().join(format!("{name}.luau")), text).unwrap();
    }
    let output = run(folder.path(), &["validate", ".", "--trust"]);
    let said = text(&output.stdout);
    let line = "warning: 4 files make a model, and a model is a .kasset file: rename them to \
        .kasset: chair.luau, lamp.luau, shelf.luau and 1 more\n";
    assert!(said.starts_with(line), "{said}");
}

/// Whatever is asked of it: it would be said as of a file that is not read.
#[test]
fn inspect_of_a_helper_says_it_gives_no_model() {
    let folder = project(&[("common.luau", "return { width = 1 }\n")]);
    for command in [
        &["inspect", "common.luau"][..],
        &["inspect", "common.luau", "--set", "width=1"],
        &["validate", "common.luau"],
    ] {
        let said = refused(folder.path(), command, 2);
        let wanted = "error: common.luau: a .luau file is a helper, which gives no model: a model \
            is a .kasset file\n";
        assert_eq!(said, wanted, "{command:?}");
    }
    // One that is not there is no helper.
    let said = refused(folder.path(), &["inspect", "gone.luau"], 3);
    assert!(!said.contains("helper"), "{said}");
}

#[test]
fn a_file_named_kassets_is_said() {
    let folder = project(&[("chair.kassets", &*right())]);
    let output = run(folder.path(), &["validate", ".", "--trust"]);
    ended(&output, 0);
    let said = text(&output.stdout);
    let line = "warning: chair.kassets makes a model, and a model is a .kasset file: rename it to \
        chair.kasset\n";
    assert!(said.starts_with(line), "{said}");
    assert!(said.ends_with("no model in the folder\n"), "{said}");
    let said = refused(folder.path(), &["inspect", "chair.kassets"], 2);
    assert!(said.contains("rename it to chair.kasset"), "{said}");
}

/// What names a script by its path, and the `.kasset` of the same name that took its place.
#[test]
fn what_names_a_script_that_is_gone_is_said() {
    let variant = "version = 1\nname = \"Blue\"\nmodel = \"stool.luau\"\n";
    let files = [
        ("stool.kasset", &*right()),
        ("kassets/variants/blue-1a2b.toml", variant),
        (
            "kassets.toml",
            "[categories]\n\"stool.luau\" = \"Seats\"\n\"gone.kasset\" = \"Seats\"\n",
        ),
    ];
    let folder = project(&files);
    let output = run(folder.path(), &["validate", ".", "--trust"]);
    ended(&output, 0);
    let said = text(&output.stdout);
    for line in [
        "warning: kassets/variants/blue-1a2b.toml: the variant `Blue` names a model that is not \
         there: stool.luau, and stool.kasset is: a model is a .kasset file\n",
        "warning: kassets.toml: the category `Seats` names a model that is not there: \
         stool.luau, and stool.kasset is: a model is a .kasset file\n",
        "warning: kassets.toml: the category `Seats` names a model that is not there: \
         gone.kasset\n",
    ] {
        assert!(said.contains(line), "{said}");
    }
    let output = run(folder.path(), &["validate", ".", "--trust", "--json"]);
    let gone = document(&output)["without_model"].clone();
    let blue = json!({
        "of": "variant", "name": "Blue", "file": "kassets/variants/blue-1a2b.toml",
        "model": "stool.luau", "beside": "stool.kasset",
    });
    assert_eq!(gone[0], blue);
    assert_eq!(gone.as_array().unwrap().len(), 3, "{gone}");
}

#[test]
fn a_project_that_is_never_trusted_says_why() {
    // The home is the root of the project of this folder.
    let home = project(&[("kassets.toml", ""), ("models/stool.kasset", &right())]);
    let from = home.path().join("models");
    let output = run_in(&home, &from, &["trust", "--json"]);
    ended(&output, 2);
    let error = &document(&output)["error"];
    assert_eq!(error["kind"], "not_trusted");
    let why = error["message"].as_str().unwrap();
    assert!(why.contains("is the home folder"), "{why}");

    // What would be refused is not proposed.
    let output = run_in(&home, &from, &["validate", "."]);
    ended(&output, 0);
    let report = text(&output.stdout);
    println!("{report}");
    assert!(report.contains("is the home folder"), "{report}");
    assert!(!report.contains("ka trust"), "{report}");
    assert!(report.contains("`--trust`"), "{report}");
    ended(&run_in(&home, &from, &["validate", ".", "--trust"]), 0);

    ended(&run_in(&home, &from, &["trust", "./nowhere"]), 3);
}

#[test]
fn a_repository_that_is_too_wide_is_no_project() {
    let above = "local above = require('../above')\nreturn ka.model({})";
    let stool = right();
    let files = [
        (".git/config", ""),
        ("above.luau", "return 1"),
        ("models/stool.kasset", &*stool),
        ("models/high.kasset", above),
    ];
    let trusts = |home: &TempDir, project: &TempDir| {
        let from = project.path().join("models");
        let output = run_in(home, &from, &["trust", "--json"]);
        ended(&output, 0);
        let models = fs::canonicalize(&from).unwrap();
        let found = document(&output);
        assert_eq!(found["projects"], json!([models.to_str().unwrap()]));
        // Nor does a script that is named read what is there.
        ended(&run_in(home, &from, &["inspect", "high.kasset"]), 1);
        ended(&run_in(home, &from, &["inspect", "stool.kasset"]), 0);
    };
    // The home itself, whose settings are versioned.
    let home = project(&files);
    trusts(&home, &home);

    // A folder where every user of the machine writes: `.git` may be from any of them.
    let shared = project(&files);
    fs::set_permissions(shared.path(), Permissions::from_mode(0o1777)).unwrap();
    trusts(&TempDir::new().unwrap(), &shared);
}

#[test]
fn inspect_lists_the_settings_and_their_limits() {
    let project = workshop();
    let from = project.path();
    let output = run(from, &["inspect", "chair.kasset"]);
    ended(&output, 0);
    let report = text(&output.stdout);
    println!("{report}");
    let settings = report.split("\n\n").find(|it| it.starts_with("settings"));
    assert_eq!(
        settings.unwrap(),
        include_str!("kept/settings.txt").trim_end()
    );
    for said in [
        "\nparts (12)\n",
        "chair",
        "textures: 12 found",
        "triangles  35,660",
    ] {
        assert!(report.contains(said), "{said}: {report}");
    }

    fs::write(
        from.join("bench.kasset"),
        BENCH.replace("(\"arms\", true)", "(\"arms\", false)"),
    )
    .unwrap();
    let output = run(from, &["inspect", "bench.kasset", "--json"]);
    ended(&output, 0);
    let found = document(&output);
    let expected: Value = serde_json::from_str(include_str!("kept/settings.json")).unwrap();
    assert_eq!(found["settings"], expected);
    assert_eq!(found["correction"], Value::Null);
    // The one that the script did not ask for is said in the text too.
    let report = text(&run(from, &["inspect", "bench.kasset"]).stdout);
    let line = report.lines().find(|it| it.contains("arm_height")).unwrap();
    assert!(line.contains("not read"), "{report}");

    // A file has none.
    let output = run(&demo(), &["inspect", "chair.glb", "--json"]);
    assert_eq!(document(&output)["settings"], Value::Null);
}

/// They are what a first script is written from: a warning there would be a false alarm, or a fault.
#[test]
fn nothing_is_said_of_the_demo_and_of_the_scripts_of_the_documents() {
    let project = workshop();
    for (from, files) in [
        (
            project.path(),
            &[
                "chair.kasset",
                "caster.kasset",
                "shelf.kasset",
                "barrier.kasset",
                "gate.kasset",
            ][..],
        ),
        (
            &*demo(),
            &[
                "chair.glb",
                "chair.fbx",
                "chair_simple.glb",
                "chair_simple.fbx",
            ][..],
        ),
    ] {
        for file in files {
            let output = run(from, &["validate", file, "--json"]);
            ended(&output, 0);
            let model = document(&output)["models"][0].clone();
            assert_eq!(model["findings"], json!([]), "{file}");
            let memory = &model["memory_bytes"];
            println!("{file}: {memory}");
            assert!(memory["shapes"].as_u64() > Some(0));
        }
    }
}

/// The object made of others, each of its scripts with its settings at their limits.
#[test]
fn the_demo_assembly_has_no_fault() {
    for name in ["corner", "bookcase", "book", "lamp", "side_table"] {
        let file = format!("corner/{name}.kasset");
        let output = run(&demo(), &["validate", &file, "--json"]);
        let found = document(&output);
        assert_eq!(found["models"][0]["findings"], json!([]), "{name}");
        ended(&output, 0);
    }

    let output = run(&demo(), &["inspect", "corner/corner.kasset", "--json"]);
    let found = document(&output);
    let made_of = |script: &str| -> Vec<u64> {
        let sources = found["sources"].as_array().unwrap().iter();
        let sources = sources.filter(|it| it["script"] == script);
        sources
            .map(|it| it["occurrences"].as_u64().unwrap())
            .collect()
    };
    for script in [
        "corner/corner.kasset",
        "corner/bookcase.kasset",
        "corner/side_table.kasset",
        "corner/lamp.kasset",
        "chair.kasset",
    ] {
        assert_eq!(made_of(script), [1], "{script}");
    }
    // Six kinds that are shown many times, and the one on the table.
    let books = made_of("corner/book.kasset");
    assert_eq!(books.len(), 7, "{books:?}");
    assert!(books.iter().sum::<u64>() > 40, "{books:?}");

    // Judged by what is held once: what is drawn goes over the number.
    let [drawn, unique] =
        ["triangles", "unique_triangles"].map(|field| found[field].as_u64().unwrap());
    println!("{drawn} triangles, {unique} unique");
    assert!(unique <= 30_000 && 30_000 < drawn, "{drawn}, {unique}");
}

#[test]
fn an_inspection_takes_the_settings_of_a_script() {
    let project = project(&[("bench.kasset", BENCH)]);
    let set = ["--set", "width=0.8", "--set", "arms=false"];
    let inspect = |more: &[&str]| {
        let args = [&["inspect", "bench.kasset"][..], more].concat();
        let output = run(project.path(), &args);
        ended(&output, 0);
        output
    };
    let paths = |found: &Value| {
        let parts = found["parts"].as_array().unwrap().iter();
        let paths = parts.map(|it| it["path"].as_str().unwrap().to_owned());
        paths.collect::<Vec<_>>()
    };

    let written = document(&inspect(&["--json"]));
    assert_eq!(written["triangles"], 36);
    assert_eq!(
        paths(&written),
        ["bench", "bench/seat", "bench/arm", "bench/base_2"]
    );

    let found = document(&inspect(&[&set[..], &["--json"]].concat()));
    assert_eq!(found["size_m"]["width"], 0.8);
    assert_eq!(found["triangles"], 24);
    assert_eq!(paths(&found), ["bench", "bench/seat", "bench/base_2"]);
    let settings = found["settings"].as_array().unwrap().iter();
    let values: Vec<_> = settings
        .map(|it| (it["name"].as_str().unwrap(), it["value"].clone()))
        .collect();
    // The others are as the script is written.
    let expected = [
        ("width", json!(0.8)),
        ("lean", json!(5.0)),
        ("share", json!(0.5)),
        ("boards", json!(4)),
        ("arms", json!(false)),
        ("arm_height", json!(0.2)),
        ("base", json!("2")),
    ];
    assert_eq!(values, expected);

    let report = text(&inspect(&set).stdout);
    let mut lines = report.lines().map(str::trim_start);
    let width = lines.find(|it| it.starts_with("width")).unwrap();
    assert!(width.contains(" 0.8 m "), "{report}");
}

#[test]
fn an_inspection_in_light_detail_counts_less() {
    let make = "return ka.part('stool', { ka.turned({ { 0.2, 0 }, { 0.2, s.width } }) })";
    let project = project(&[("stool.kasset", &with_make(make))]);
    let inspect = |more: &[&str]| {
        let args = [&["inspect", "stool.kasset"][..], more].concat();
        let output = run(project.path(), &args);
        ended(&output, 0);
        output
    };
    let light = document(&inspect(&["--detail", "light", "--json"]));
    let fine = document(&inspect(&["--detail", "fine", "--json"]));
    let count = |found: &Value| found["triangles"].as_u64().unwrap();
    assert!(count(&light) < count(&fine), "{light:#}");
    // Fine is what is made when nothing is said.
    assert_eq!(document(&inspect(&["--json"])), fine);
    assert_eq!(
        (&light["detail"], &fine["detail"]),
        (&json!("light"), &json!("fine"))
    );
    assert_eq!(fine["variant"], Value::Null);
    let report = text(&inspect(&["--detail", "light"]).stdout);
    assert!(report.contains("\ndetail     light\n"), "{report}");
}

/// Runs `ka inspect` on the bench, in a home that is kept.
fn inspect_bench(project: &TempDir, home: &TempDir, more: &[&str]) -> Output {
    let binary = Path::new(env!("CARGO_BIN_EXE_kassets"));
    let mut command = command(binary, project.path(), home);
    let output = command
        .args(["inspect", "bench.kasset"])
        .args(more)
        .output();
    let output = output.expect("kassets starts");
    ended(&output, 0);
    output
}

#[test]
fn a_trial_is_inspected() {
    let (project, home) = (project(&[("bench.kasset", BENCH)]), TempDir::new().unwrap());
    let inspect = |more: &[&str]| inspect_bench(&project, &home, more);
    let settled = document(&inspect(&["--json"]));
    assert_eq!(settled["trial"], false);
    let output = inspect(&["--trial", "--json"]);
    assert!(text(&output.stderr).contains("nothing is changed on this model"));
    assert_eq!(document(&output)["triangles"], settled["triangles"]);

    let real = fs::canonicalize(project.path()).unwrap();
    let state = state::path(Some(home.path().as_os_str()), None).unwrap();
    let trial =
        Trials::beside(&state).open(&Folder::open(&real).unwrap(), &real.join("bench.kasset"));
    let file = trial.unwrap().file;
    let mut tried = changes(&[("base", Given::Word("block".into()))], &[]);
    let hidden = Settings {
        hidden: true,
        ..Settings::default()
    };
    tried.put(Target::Object("bench/arm".into()), hidden);
    file.give(tried);
    file.write().unwrap();

    let base = |found: &Value| {
        let all = found["settings"].as_array().unwrap();
        let base = all.iter().find(|it| it["name"] == "base").unwrap();
        base["value"].clone()
    };
    let paths = |found: &Value| {
        let parts = found["parts"].as_array().unwrap().iter();
        parts.map(|it| it["path"].clone()).collect::<Vec<_>>()
    };
    let found = document(&inspect(&["--trial", "--json"]));
    assert_eq!(
        (&found["trial"], base(&found)),
        (&json!(true), json!("block"))
    );
    let there = paths(&found);
    assert!(there.contains(&json!("bench/base_block")), "{there:?}");
    assert!(!there.contains(&json!("bench/arm")), "{there:?}");
    let report = text(&inspect(&["--trial"]).stdout);
    assert!(
        report.contains("\ntrial      with what is tried on it\n"),
        "{report}"
    );
    // Only when it is asked for.
    assert_eq!(document(&inspect(&["--json"])), settled);
    assert!(!text(&inspect(&[]).stdout).contains("\ntrial "));
}

#[test]
fn the_trial_of_a_variant_is_inspected() {
    let (project, home) = (project(&[("bench.kasset", BENCH)]), TempDir::new().unwrap());
    let real = fs::canonicalize(project.path()).unwrap();
    let folder = Folder::open(&real).unwrap();
    let width = |width: f64| changes(&[("width", Given::Number(width))], &[]);
    let variants = Variants::of(&folder).unwrap();
    let kept = variants.keep(&real.join("bench.kasset"), "Wide", &width(1.5));
    let kept = kept.unwrap();
    let state = state::path(Some(home.path().as_os_str()), None).unwrap();
    let trial = Trials::beside(&state).open_on(&folder, &kept).unwrap().file;
    trial.give(width(1.8));
    trial.write().unwrap();

    let said = |more: &[&str]| {
        let found = document(&inspect_bench(
            &project,
            &home,
            &[more, &["--json"]].concat(),
        ));
        let value = found["settings"][0]["value"].as_f64().unwrap();
        (value, found["variant"]["name"].clone())
    };
    assert_eq!(said(&["--variant", "Wide"]), (1.5, json!("Wide")));
    assert_eq!(
        said(&["--variant", "Wide", "--trial"]),
        (1.8, json!("Wide"))
    );
    // It is not the one of the model.
    assert_eq!(said(&["--trial"]), (1.2, Value::Null));
}

#[test]
fn a_setting_that_a_script_does_not_take_is_refused() {
    let project = project(&[("bench.kasset", BENCH)]);
    let glb = demo().join("chair.glb");
    let glb = glb.to_str().unwrap();
    let cases: [(&str, &[&str], &str); 7] = [
        (
            "bench.kasset",
            &["--set", "widht=1"],
            "bench.kasset: there is no setting \"widht\": \"width\"?",
        ),
        (
            "bench.kasset",
            &["--set", "width=3"],
            "the setting \"width\" is 3: from 0.6 to 2 metres",
        ),
        (
            "bench.kasset",
            &["--set", "width=1", "--set", "width=1.1"],
            "gives \"width\" twice",
        ),
        (
            "bench.kasset",
            &["--set", "detail=light"],
            "the detail is no setting",
        ),
        ("bench.kasset", &["--variant", "Blue"], "no variant `Blue`"),
        (glb, &["--set", "width=1"], "--set goes with a script"),
        (glb, &["--detail", "light"], "--detail goes with a script"),
    ];
    for (model, more, what) in cases {
        let said = |verb: &str| refused(project.path(), &[&[verb, model][..], more].concat(), 2);
        let inspected = said("inspect");
        assert!(inspected.contains(what), "{what}: {inspected}");
        assert_eq!(inspected, said("render"));
    }
}

#[test]
fn validate_finds_the_limit_that_breaks_the_script() {
    let breaks = "if s.width > 0.6 then\nerror('too wide')\nend\n\
                  return ka.part('thing', { ka.box(s.width, 1, 1) })";
    let project = project(&[
        ("wide.kasset", &with_make(breaks)),
        ("right.kasset", &right()),
    ]);
    let from = project.path();

    let output = run(from, &["validate", "wide.kasset", "--json"]);
    ended(&output, 1);
    let found = document(&output);
    println!("{found:#}");
    let model = &found["models"][0];
    // As it is written, it is a model.
    assert_eq!(model["error"], Value::Null);
    assert_eq!(model["tried"], 2);
    let broken = json!([{
        "variant": null,
        "setting": "width",
        "value": 0.7,
        "error": {
            "kind": "script_failed", "file": "wide.kasset", "place": null, "line": 5,
            "message": "too wide", "detail": null,
        },
    }]);
    assert_eq!(model["broken"], broken);
    assert_eq!(found["counts"]["errors"], 1);
    let said = text(&output.stderr);
    let line = "error: wide.kasset:5: with width = 0.7: too wide\n";
    assert_eq!(said, line);

    let output = run(from, &["validate", "wide.kasset"]);
    ended(&output, 1);
    let report = text(&output.stdout);
    println!("{report}");
    let lines = "error: wide.kasset\n  wide.kasset:5: with width = 0.7: too wide\n";
    assert!(report.starts_with(lines), "{report}");

    ended(&run(from, &["validate", "right.kasset"]), 0);

    // The other choices and the other side of a switch, one at a time.
    let base = BENCH.replace(
        "local _ = s.lean",
        "if s.base == \"block\" or not s.arms or s.lean == 20 or s.boards == 2 then error(\"no\") end\n\t\tlocal _ = s.lean",
    );
    fs::write(from.join("bench.kasset"), base).unwrap();
    let output = run(from, &["validate", "bench.kasset", "--json"]);
    ended(&output, 1);
    let found = document(&output);
    let broken = found["models"][0]["broken"].as_array().unwrap().iter();
    let broken: Vec<_> = broken
        .map(|it| (it["setting"].as_str().unwrap(), it["value"].clone()))
        .collect();
    let wanted = [
        ("lean", json!(20.0)),
        ("boards", json!(2)),
        ("arms", json!(false)),
        ("base", json!("block")),
    ];
    assert_eq!(broken, wanted);
}

#[test]
fn the_demo_chair_holds_at_all_its_limits() {
    let project = workshop();
    let output = run(project.path(), &["validate", ".", "--trust"]);
    ended(&output, 0);
    let report = text(&output.stdout);
    println!("{report}");
    assert_eq!(
        report,
        "5 models: 0 with errors, 0 with warnings, 5 right\n"
    );
}

#[test]
fn two_parts_of_one_name_in_one_place_are_said() {
    let make = "local leg = ka.part('leg', { ka.box(0.1, 1, 0.1) })\n\
                return ka.part('table', { leg, leg:move(1, 0, 0), leg:move(2, 0, 0), ka.part('top', { leg }) })";
    let project = project(&[("table.kasset", &with_make(make))]);
    let output = run(project.path(), &["validate", "table.kasset", "--json"]);
    ended(&output, 0);
    let found = document(&output);
    let findings = json!([{
        "kind": "same_name", "place": "table/leg", "count": 1,
        "message": "3 parts have this name here: only their order tells them apart",
        "object": "table/leg", "material": null, "limit": null, "conflict": null,
    }]);
    assert_eq!(found["models"][0]["findings"], findings);
    assert_eq!(found["counts"]["warnings"], 1);
}

#[test]
fn an_error_gives_its_line_in_text_and_in_json() {
    let project = workshop();
    let from = project.path();
    let chair = fs::read_to_string(from.join("chair.kasset")).unwrap();
    let wrong = chair.replacen("width = s.width * 0.88", "width = s.widht * 0.88", 1);
    let line = wrong.lines().position(|it| it.contains("s.widht")).unwrap() + 1;
    fs::write(from.join("chair.kasset"), wrong).unwrap();

    let what = "there is no setting \"widht\": \"width\"?";
    let commands: [&[&str]; 2] = [&["inspect", "chair.kasset"], &["render", "chair.kasset"]];
    for args in commands {
        let said = refused(from, args, 1);
        assert_eq!(said, format!("error: chair.kasset:{line}: {what}\n"));
        let output = run(from, &[args, &["--json"]].concat());
        ended(&output, 1);
        let error = json!({
            "kind": "script_failed", "file": "chair.kasset", "place": null, "line": line,
            "message": what, "detail": null,
        });
        assert_eq!(document(&output)["error"], error);
    }
    let output = run(from, &["validate", "chair.kasset"]);
    ended(&output, 1);
    let report = text(&output.stdout);
    let said = format!("error: chair.kasset\n  chair.kasset:{line}: {what}\n");
    assert!(report.starts_with(&said), "{report}");

    // The script that is wrong may be another one: it is named from the current folder.
    fs::write(from.join("chair.kasset"), chair).unwrap();
    let caster = fs::read_to_string(from.join("caster.kasset")).unwrap();
    fs::write(from.join("caster.kasset"), format!("{caster} )")).unwrap();
    let above = from.parent().unwrap();
    let name = from.file_name().unwrap().to_str().unwrap();
    let said = refused(above, &["inspect", &format!("{name}/chair.kasset")], 1);
    assert!(
        said.starts_with(&format!("error: {name}/caster.kasset:")),
        "{said}"
    );

    // An error without a line has a null one, that of a file too.
    let output = run(from, &["inspect", "gone.kasset", "--json"]);
    ended(&output, 3);
    let error = &document(&output)["error"];
    assert_eq!(
        (&error["kind"], &error["line"]),
        (&json!("unreadable"), &Value::Null)
    );
    assert_eq!(error["file"], "gone.kasset");
}

#[test]
fn a_script_that_takes_too_much_is_an_error() {
    let project = project(&[
        ("endless.kasset", "while true do end\nreturn ka.model({})"),
        (
            "greedy.kasset",
            "local all = {}\nfor i = 1, 1e9 do all[i] = { i } end\nreturn ka.model({})",
        ),
        ("words.kasset", "this is not Luau, but ka.model({})"),
        ("text.kasset", "return 'ka'"),
    ]);
    for (script, kind) in [
        ("endless.kasset", "too_long"),
        ("greedy.kasset", "too_large"),
        ("words.kasset", "not_luau"),
        ("text.kasset", "script_failed"),
    ] {
        let output = run(project.path(), &["inspect", script, "--json"]);
        ended(&output, 1);
        assert_eq!(document(&output)["error"]["kind"], kind, "{script}");
    }
}

#[test]
fn a_value_that_a_setting_does_not_take_is_a_wrong_command() {
    let project = project(&[("bench.kasset", BENCH)]);
    let from = project.path();
    let small = ["--size", "16x16", "--driver", "software", "--force"];
    for (given, what) in [
        (
            &["widht=1"][..],
            "bench.kasset: there is no setting \"widht\": \"width\"?",
        ),
        (
            &["width=3"],
            "the setting \"width\" is 3: from 0.6 to 2 metres",
        ),
        (
            &["width=0,7"],
            "the setting \"width\" is \"0,7\": a number is asked for, as 0.7",
        ),
        (
            &["width=70cm"],
            "the setting \"width\" is \"70cm\": a number is asked for",
        ),
        (&["width=1e400"], "the setting \"width\" is infinite"),
        (&["width=nan"], "the setting \"width\" is not a number"),
        (
            &["width=true"],
            "the setting \"width\" is \"true\": a number is asked for",
        ),
        (
            &["boards=2.5"],
            "the setting \"boards\" is 2.5: a whole number",
        ),
        (
            &["arms=no"],
            "the setting \"arms\" is \"no\": true or false is asked for",
        ),
        (&["base=3"], "one of \"2\", \"true\", \"block\""),
        (&["width="], "has no value"),
        (&["width"], "NAME=VALUE"),
        (&["=1"], "NAME=VALUE"),
        (&["width=1", "width=1.1"], "gives \"width\" twice"),
        (&["detail=light"], "--detail"),
    ] {
        let mut args = vec!["render", "bench.kasset"];
        args.extend(small);
        args.extend(given.iter().flat_map(|it| ["--set", it]));
        let said = refused(from, &args, 2);
        assert!(said.starts_with("error: "), "{said}");
        assert!(said.contains(what), "{what}: {said}");
    }
    // A choice that looks like a number or a switch is a word.
    for given in [
        "base=true",
        "base=2",
        "width=.7",
        "boards=1e1",
        "arms=false",
    ] {
        let mut args = vec!["render", "bench.kasset", "--set", given];
        args.extend(small);
        ended(&run(from, &args), 0);
    }

    // They go with a script.
    let glb = demo().join("chair.glb");
    let glb = glb.to_str().unwrap();
    for more in [["--set", "width=1"], ["--detail", "light"]] {
        let mut args = vec!["render", glb];
        args.extend(more);
        let said = refused(from, &args, 2);
        assert!(said.contains("goes with a script"), "{said}");
    }
}

#[test]
fn the_detail_that_is_asked_for_is_the_one_of_the_script() {
    let make = "if s.detail == 'light' then error('light') end\n\
                return ka.part('thing', { ka.box(s.width, 1, 1) })";
    let project = project(&[("thing.kasset", &with_make(make))]);
    let small = ["--size", "16x16", "--driver", "software", "--force"];
    for (more, code) in [
        (&[][..], 0),
        (&["--detail", "fine"], 0),
        (&["--detail", "light"], 1),
        (&["--detail", "rough"], 2),
    ] {
        let mut args = vec!["render", "thing.kasset"];
        args.extend(small);
        args.extend(more);
        ended(&run(project.path(), &args), code);
    }
}

#[test]
fn a_variant_gives_its_settings_to_the_script() {
    let project = project(&[("bench.kasset", BENCH)]);
    let from = project.path();
    let block = [
        ("base", Given::Word("block".into())),
        ("arms", Given::Switch(false)),
    ];
    // The arm sleeps, and the shelf was never there.
    keep(
        from,
        "bench.kasset",
        "Block",
        &changes(&block, &["bench/arm"]),
    );
    let old = [("width", Given::Number(9.0)), ("depth", Given::Number(1.0))];
    keep(
        from,
        "bench.kasset",
        "Old",
        &changes(&old, &["bench/shelf"]),
    );

    let draw = |more: &[&str]| {
        let mut args = vec!["render", "bench.kasset", "--output", "bench.png", "--force"];
        args.extend(["--size", "128x128", "--driver", "software", "--json"]);
        args.extend(more);
        let output = run(from, &args);
        ended(&output, 0);
        let picture = fs::read(from.join("bench.png")).unwrap();
        (picture, document(&output), text(&output.stderr))
    };
    let (as_kept, report, said) = draw(&["--variant", "Block"]);
    let (as_set, ..) = draw(&["--set", "base=block", "--set", "arms=false"]);
    assert!(as_kept == as_set, "the same model, drawn twice");
    assert_eq!(report["variant"]["name"], "Block");
    // Its arm only sleeps.
    assert_eq!(report["drawing_findings"], json!([]), "{said}");
    // What is typed comes over what was kept.
    let (over, ..) = draw(&["--variant", "Block", "--set", "arms=true"]);
    assert!(over != as_kept);

    let (as_kept, report, said) = draw(&["--variant", "Old"]);
    println!("{said}");
    let (as_set, ..) = draw(&["--set", "width=2"]);
    assert!(as_kept == as_set, "the nearest limit");
    assert!(
        said.contains("the setting \"width\" is 9: from 0.6 to 2 metres. 2 is used"),
        "{said}"
    );
    assert!(said.contains("there is no setting \"depth\""), "{said}");
    assert_eq!(report["drawing_findings"][0]["kind"], "part_gone");

    let found = document(&run(from, &["inspect", "bench.kasset", "--json"]));
    let lost = |at: usize| found["variants"][at]["lost"].as_array().unwrap().len();
    assert_eq!((lost(0), lost(1)), (0, 1), "{found:#}");

    let found = document(&run(from, &["validate", "bench.kasset", "--json"]));
    let findings = found["models"][0]["findings"].as_array().unwrap().iter();
    let kinds: Vec<_> = findings.map(|it| it["kind"].as_str().unwrap()).collect();
    assert_eq!(
        kinds,
        ["setting_unmet", "setting_unmet", "part_gone"],
        "{found:#}"
    );
}

#[test]
fn nothing_of_a_script_acts_on_the_terminal() {
    let red = "\u{1b}[31mred";
    let acts =
        "ka.length('width', 0.5, { min = 0.4, max = 0.7, group = 'a\\27[31mb', note = 'c\\nd' })";
    let settings = right().replace("ka.length('width', 0.5, { min = 0.4, max = 0.7 })", acts);
    let name = format!("{red}.kasset");
    let project = project(&[
        ("says.kasset", "error('\\27[31mred')\nreturn ka.model({})"),
        (&name, "error('a\\nb')\nreturn ka.model({})"),
        ("settings.kasset", &settings),
    ]);
    let commands: [&[&str]; 6] = [
        &["inspect", "says.kasset"],
        &["inspect", &name],
        &["inspect", "settings.kasset"],
        &["validate", &name],
        &["validate", "."],
        &["validate", ".", "--trust"],
    ];
    for args in commands {
        let output = run(project.path(), args);
        let all = text(&output.stdout) + &text(&output.stderr);
        println!("{all}");
        assert!(!all.contains('\u{1b}'), "{args:?}: {all:?}");
        assert!(!all.is_empty());
    }
}

#[test]
fn a_picture_never_takes_the_place_of_a_texture_of_a_script() {
    let make = "ka.material('wood', { texture = { color = './wood.png' } })\n\
                return ka.part('thing', { ka.box(s.width, 1, 1) })";
    let project = project(&[
        ("thing.kasset", &with_make(make)),
        ("wood.png", "a picture"),
    ]);
    let args = ["render", "thing.kasset", "--output", "wood.png", "--force"];
    let said = refused(project.path(), &args, 2);
    assert!(said.contains("never written over"), "{said}");
    assert_eq!(
        fs::read(project.path().join("wood.png")).unwrap(),
        b"a picture"
    );
}

#[test]
fn the_assemblies_of_the_document_that_run_today_do() {
    let written = include_str!("../../../docs/assemblies.md");
    let blocks = written.split("```lua\n").skip(1);
    let blocks = blocks.map(|block| block.split("```").next().unwrap());
    let today: Vec<&str> = blocks.filter(|it| it.contains("It runs today")).collect();
    let [table, street, library] = today[..] else {
        panic!("{} examples", today.len());
    };
    let project = workshop();
    fs::write(project.path().join("table.kasset"), table).unwrap();
    fs::write(project.path().join("street.kasset"), street).unwrap();
    fs::write(project.path().join("library.kasset"), library).unwrap();
    for (name, expected) in [
        (
            "table.kasset",
            ["dining/table", "dining/chair_back_left/frame/seat"],
        ),
        (
            "street.kasset",
            ["street/north/lamp_1/head", "street/south/lamp_1/head"],
        ),
        (
            "library.kasset",
            ["library/shelf/board_1", "library/book_12"],
        ),
    ] {
        let output = run(project.path(), &["inspect", name, "--json"]);
        ended(&output, 0);
        let found = document(&output);
        let paths = found["parts"].as_array().unwrap().iter();
        let paths: Vec<&str> = paths.map(|part| part["path"].as_str().unwrap()).collect();
        for path in expected {
            assert!(paths.contains(&path), "{path} is not in {paths:?}");
        }
        assert_eq!(found["findings"], json!([]), "{name}");
    }
}

/// Three boxes, each made for itself: they are drawn from one mesh of 12 triangles.
const BOXES: &str = "\
local oak = ka.material('oak', { tint = '#cdb48a' })
local box = ka.model({ version = 1, make = function()
	return ka.part('box', { ka.box(1, 1, 1):paint(oak) })
end })
return ka.model({ version = 1, make = function()
	local things = {}
	for i = 1, 3 do
		things[i] = box:make():move(2 * i, 0, 0):named('box_' .. i)
	end
	return ka.part('boxes', things)
end })
";

/// The triangles that are drawn, those that are held, and the meshes these are in.
fn counts(found: &Value) -> [Value; 3] {
    ["triangles", "unique_triangles", "meshes"].map(|key| found[key].clone())
}

#[test]
fn a_shared_mesh_counts_once_in_unique() {
    let triangle = json!({"primitives": [{"attributes": {"POSITION": 0}}]});
    let nodes = |second: usize| {
        json!([
            {"name": "seat", "mesh": 0, "children": [1]},
            {"name": "back", "mesh": second, "translation": [0.0, 0.0, 0.5]},
        ])
    };
    // No part shows the second mesh of the first file.
    let meshes = json!({"meshes": [triangle, triangle]});
    let project = project(&[
        ("shared.gltf", &gltf(nodes(0), meshes.clone())),
        ("apart.gltf", &gltf(nodes(1), meshes)),
        ("boxes.kasset", BOXES),
    ]);
    let from = project.path();
    for (file, expected, said) in [
        ("shared.gltf", [2, 1, 1], "2 drawn, 1 unique, in 1 mesh"),
        // Nothing is shared: one number says both.
        ("apart.gltf", [2, 2, 2], "2, in 2 meshes"),
        (
            "boxes.kasset",
            [36, 12, 1],
            "36 drawn, 12 unique, in 1 mesh",
        ),
    ] {
        let expected = expected.map(|count| json!(count));
        let found = document(&run(from, &["inspect", file, "--json"]));
        assert_eq!(counts(&found), expected, "{file}");
        let found = document(&run(from, &["validate", file, "--json"]));
        assert_eq!(counts(&found["models"][0]), expected, "{file}");
        let line = format!("\ntriangles  {said}\n");
        for command in ["inspect", "validate"] {
            let report = text(&run(from, &[command, file]).stdout);
            let report = format!("\n{report}");
            assert!(report.contains(&line), "{command}: {report}");
        }
    }

    // One that cannot be read has none.
    fs::write(from.join("bad.glb"), "no").unwrap();
    let found = document(&run(from, &["validate", "bad.glb", "--json"]));
    assert!(found["models"][0].get("unique_triangles").is_some());
    let none = [Value::Null, Value::Null, Value::Null];
    assert_eq!(counts(&found["models"][0]), none);
}

#[test]
fn triangles_are_still_those_drawn() {
    let project = project(&[("boxes.kasset", BOXES)]);
    let found = document(&run(project.path(), &["inspect", "boxes.kasset", "--json"]));
    assert_eq!(found["triangles"], 36);
    // Each part has its own, whatever it shares.
    let parts = found["parts"].as_array().unwrap().iter();
    let parts: Vec<_> = parts.map(|part| part["triangles"].clone()).collect();
    assert_eq!(parts, [0, 12, 12, 12]);
}

#[test]
fn a_tinted_occurrence_counts_in_a_variant() {
    let project = project(&[("boxes.kasset", BOXES), ("kassets.toml", "")]);
    let from = project.path();
    let tinted = changes(&[], &["boxes/box_2"]);
    keep(from, "boxes.kasset", "Blue", &tinted);
    let asked = ["boxes.kasset", "--variant", "Blue"];
    let output = run(from, &[&["inspect", "--json"][..], &asked].concat());
    ended(&output, 0);
    // In a file the material is on the mesh: the tinted box has its own.
    let found = counts(&document(&output));
    assert_eq!(found, [json!(36), json!(24), json!(2)]);

    let export = ["export", "--to", "blue.glb"];
    ended(&run(from, &[&export[..], &asked].concat()), 0);
    let written = document(&run(from, &["inspect", "blue.glb", "--json"]));
    assert_eq!(counts(&written), found);
}

/// A stool with three legs, and an armrest with its mirror.
const STOOL: &str = "local wood = ka.material('wood', {})
return ka.model({ version = 1, make = function()
	local leg = ka.part('leg_1', { ka.box(0.05, 0.4, 0.05):paint(wood) })
	local arm = ka.part('arm_left', {
		ka.box(0.1, 0.5, 0.1):paint(wood),
		ka.box(0.3, 0.1, 0.1):move(0.2, 0.2, 0):paint(wood),
		ka.box(0.1, 0.1, 0.2):move(0, 0, 0.15):paint(wood),
	}):move(1, 0, 0)
	return ka.part('stool', {
		ka.part('seat', { ka.box(0.5, 0.04, 0.4):paint(wood) }),
		leg:move(-0.5, 0, 0.5),
		leg:named('leg_2'):turn('y', 30):move(0, 0, 0.5),
		leg:named('leg_3'):move(0.5, 0, 0.5),
		arm,
		arm:mirror('x'):named('arm_right'),
	})
end })
";

/// The rows of the parts in the text, with one space between their cells.
fn rows_of_parts(report: &str) -> Vec<String> {
    let parts = report.split("\n\n").find(|it| it.starts_with("parts ("));
    let words = |line: &str| line.split_whitespace().collect::<Vec<_>>().join(" ");
    parts.unwrap().lines().map(words).collect()
}

#[test]
fn a_model_made_by_a_script_says_its_copies() {
    let project = project(&[("stool.kasset", STOOL)]);
    let output = run(project.path(), &["inspect", "stool.kasset", "--json"]);
    ended(&output, 0);
    let expected = json!([
        [
            {"path": "stool/leg_1", "mirrored": false},
            {"path": "stool/leg_2", "mirrored": false},
            {"path": "stool/leg_3", "mirrored": false},
        ],
        [
            {"path": "stool/arm_left", "mirrored": false},
            {"path": "stool/arm_right", "mirrored": true},
        ],
    ]);
    assert_eq!(document(&output)["same"]["groups"], expected);

    let output = run(project.path(), &["inspect", "stool.kasset"]);
    ended(&output, 0);
    let report = text(&output.stdout);
    let expected = [
        "stool 0",
        "seat 12 wood",
        "leg_1 12 wood ×3: leg_2, leg_3",
        "arm_left 36 wood ×2: arm_right (mirrored)",
    ];
    assert_eq!(rows_of_parts(&report)[2..], expected, "{report}");
}

/// The material that counts is the one of the model, and what is hidden is not there any more.
#[test]
fn a_variant_has_the_same_objects_as_its_model() {
    let project = project(&[("kassets.toml", ""), ("stool.kasset", STOOL)]);
    let mut blue = changes(&[], &["stool/leg_1"]);
    let hidden = Settings {
        hidden: true,
        ..Settings::default()
    };
    blue.put(Target::Object("stool/leg_2".into()), hidden.clone());
    blue.put(Target::Object("stool/arm_left".into()), hidden);
    keep(project.path(), "stool.kasset", "Blue", &blue);

    let asked = ["inspect", "stool.kasset", "--variant", "Blue"];
    let output = run(project.path(), &[&asked[..], &["--json"]].concat());
    ended(&output, 0);
    let expected = json!([[
        {"path": "stool/leg_1", "mirrored": false},
        {"path": "stool/leg_3", "mirrored": false},
    ]]);
    assert_eq!(document(&output)["same"]["groups"], expected);

    let output = run(project.path(), &asked);
    ended(&output, 0);
    let report = text(&output.stdout);
    let rows = rows_of_parts(&report);
    // The list has two things to say: they do not wear the same any more.
    assert_eq!(rows.len(), 7, "{report}");
    assert!(rows[4].starts_with("leg_1 12 "), "{report}");
    assert!(rows[4].ends_with(" ×2: leg_3"), "{report}");
    assert!(rows[5].starts_with("leg_3 12 "), "{report}");
    assert!(rows[6].starts_with("arm_right 36 "), "{report}");
}

/// A stool on a cushion of its own, whose model stays in the script.
const CUSHIONED: &str = "\
local cushion = ka.model({ version = 1, make = function()
	return ka.part('cushion', { ka.box(0.4, 0.1, 0.4) })
end })
return ka.model({
	version = 1,
	settings = {
		ka.length('height', 0.5, { min = 0.3, max = 0.9 }),
		ka.whole('feet', 4, { min = 3, max = 6 }),
		ka.choice('wood', 'oak', { 'oak', 'birch' }),
		ka.switch('back', true),
	},
	make = function(s)
		local things = { cushion:make():move(0, s.height, 0) }
		for i = 1, s.feet do
			local foot = ka.box(0.05, s.height, 0.05):move(0.1 * i, 0, 0)
			table.insert(things, ka.part('foot_' .. i, { foot }))
		end
		return ka.part('stool', things)
	end,
})
";

/// The sources that `inspect` says, with the settings they were given and without the others, nor their
/// keys, which `identities.rs` is about.
fn given(found: &Value) -> Value {
    let mut sources = found["sources"].clone();
    for source in sources.as_array_mut().unwrap() {
        let source = source.as_object_mut().unwrap();
        for apart in ["other_settings", "key", "label"] {
            assert!(source.remove(apart).is_some(), "{apart}: {source:?}");
        }
    }
    sources
}

/// What `inspect` says in JSON of a script, once it ended well.
#[track_caller]
fn inspected(from: &Path, args: &[&str]) -> Value {
    let output = run(from, &[&["inspect", "--json"][..], args].concat());
    ended(&output, 0);
    document(&output)
}

/// The parts that have a source, with its place in the list.
fn occurrences(found: &Value) -> Vec<(&str, u64)> {
    let parts = found["parts"].as_array().unwrap().iter();
    let own = parts.filter_map(|it| Some((it["path"].as_str()?, it["source"].as_u64()?)));
    own.collect()
}

/// The colours come from a module, as a palette shared by many scripts would.
#[test]
fn a_choice_says_its_colours() {
    let woods = "return { words = { 'oak', 'walnut', 'black_ash' },\n\
        colours = { oak = '#B98F5D', black_ash = '#2a2826' } }";
    let script = "local woods = require('./woods')
return ka.model({ version = 1,
    settings = {
        ka.choice('wood', 'oak', woods.words, { colours = woods.colours }),
        ka.choice('foot', 'round', { 'round', 'square' }),
    },
    make = function(s)
        return ka.part(s.wood .. '_' .. s.foot, { ka.box(1, 1, 1) })
    end })";
    let project = project(&[("woods.luau", woods), ("stool.kasset", script)]);
    let settings = inspected(project.path(), &["stool.kasset"])["settings"].clone();
    assert_eq!(
        settings[0]["colours"],
        json!({ "oak": "#b98f5d", "black_ash": "#2a2826" })
    );
    assert_eq!(settings[1]["colours"], Value::Null);
    // The word stays the only name.
    let args = ["stool.kasset", "--set", "wood=black_ash"];
    let found = inspected(project.path(), &args);
    assert_eq!(found["settings"][0]["value"], "black_ash");
}

#[test]
fn an_occurrence_says_its_script_and_settings() {
    let room = "\
local stool = require('./stool.kasset')
return ka.model({ version = 1, make = function()
	local things = {}
	local function add(at, one)
		table.insert(things, one:move(at, 0, 0):named('stool_' .. at))
	end
	add(1, stool:make())
	add(2, stool:make({ feet = 3, height = 0.45, wood = 'birch', back = false, detail = 'light' }))
	add(3, stool:make({ detail = 'light', back = false, wood = 'birch', height = 0.45, feet = 3 }))
	add(4, stool:make({ height = 0.5 }))
	return ka.part('room', things)
end })
";
    let project = project(&[
        ("room.kasset", room),
        ("stool.kasset", CUSHIONED),
        ("alone.kasset", &right()),
        (
            "file.gltf",
            &gltf(json!([{"name": "box", "mesh": 0}]), json!({})),
        ),
    ]);
    let from = project.path();
    let found = inspected(from, &["room.kasset"]);
    // Two calls that say the same in another order are one, and what is given counts as given, also
    // when the script says the same. The cushion of a light stool is light too: it is another one.
    let expected = json!([
        {"script": "room.kasset", "line": null, "settings": {}, "variant": null, "file": null, "by": null, "occurrences": 1},
        {"script": "stool.kasset", "line": null, "settings": {}, "variant": null, "file": null, "by": 0, "occurrences": 1},
        {"script": "stool.kasset", "line": 1, "settings": {}, "variant": null, "file": null, "by": 1, "occurrences": 2},
        {
            "script": "stool.kasset", "line": null, "variant": null, "file": null, "by": 0, "occurrences": 2,
            "settings": {
                "height": 0.45, "feet": 3, "wood": "birch", "back": false, "detail": "light",
            },
        },
        {"script": "stool.kasset", "line": 1, "settings": {}, "variant": null, "file": null, "by": 3, "occurrences": 2},
        {"script": "stool.kasset", "line": null, "settings": {"height": 0.5}, "variant": null, "file": null, "by": 0, "occurrences": 1},
    ]);
    assert_eq!(given(&found), expected, "{:#}", found["sources"]);
    // Beside them, the others, with the values they were made with.
    let expected = json!([
        {"name": "feet", "value": 4, "is_read": true, "from": "script"},
        {"name": "wood", "value": "oak", "is_read": false, "from": "script"},
        {"name": "back", "value": true, "is_read": false, "from": "script"},
    ]);
    assert_eq!(found["sources"][5]["other_settings"], expected);
    let not_given = |at: usize| {
        found["sources"][at]["other_settings"]
            .as_array()
            .unwrap()
            .len()
    };
    assert_eq!([0, 1, 2, 3].map(not_given), [0, 4, 0, 0]);
    let expected = [
        ("room", 0),
        ("room/stool_1", 1),
        ("room/stool_1/cushion", 2),
        ("room/stool_2", 3),
        ("room/stool_2/cushion", 4),
        ("room/stool_3", 3),
        ("room/stool_3/cushion", 4),
        ("room/stool_4", 5),
        ("room/stool_4/cushion", 2),
    ];
    assert_eq!(occurrences(&found), expected);

    // The same list each time.
    assert_eq!(inspected(from, &["room.kasset"]), found);

    let report = text(&run(from, &["inspect", "room.kasset"]).stdout);
    println!("{report}");
    let said = report.split("\n\n").find(|it| it.starts_with("made of"));
    let expected = "\
made of (6)
  source          times  asked by      settings                                          not given
  room.kasset     1
  stool.kasset    1      room.kasset                                                     height = 0.5, feet = 4, wood = oak, back = true
  stool.kasset:1  2      stool.kasset
  stool.kasset    2      room.kasset   height = 0.45, feet = 3, wood = birch, back = false, detail = light
  stool.kasset:1  2      stool.kasset                                                    detail = light
  stool.kasset    1      room.kasset   height = 0.5                                      feet = 4, wood = oak, back = true";
    assert_eq!(said, Some(expected));

    // A script that uses no other is made of itself, with what the command gives it.
    let found = inspected(from, &["alone.kasset", "--set", "width=0.6"]);
    let expected = json!([{
        "script": "alone.kasset", "line": null, "settings": {"width": 0.6}, "variant": null, "file": null, "by": null,
        "occurrences": 1,
    }]);
    assert_eq!(given(&found), expected);
    let report = text(&run(from, &["inspect", "alone.kasset"]).stdout);
    assert!(!report.contains("made of"), "{report}");

    // A file has no source.
    let found = inspected(from, &["file.gltf"]);
    let of_file = [found.get("sources"), found["parts"][0].get("source")];
    assert_eq!(of_file, [Some(&Value::Null); 2]);
}

#[test]
fn a_copy_keeps_its_source() {
    let script = "\
local box = ka.model({
	version = 1,
	settings = { ka.length('width', 1, { min = 0.5, max = 3 }) },
	make = function(s)
		return ka.part('box', { ka.part('lid', { ka.box(s.width, 1, 1) }) })
	end,
})
return ka.model({ version = 1, make = function()
	local one = box:make({ width = 2 })
	local bare = ka.part('bare', { ka.box(1, 1, 1) })
	return ka.part('boxes', {
		one,
		one:named('named'),
		one:move(5, 0, 0):named('moved'),
		one:turn('y', 90):named('turned'),
		one:mirror('x'):named('mirrored'),
		ka.part('shelf', { one:named('first'):named('copy') }),
		bare,
		bare:move(9, 0, 0):named('other'),
	})
end })
";
    let project = project(&[("boxes.kasset", script)]);
    let found = inspected(project.path(), &["boxes.kasset"]);
    let expected = json!([
        {"script": "boxes.kasset", "line": null, "settings": {}, "variant": null, "file": null, "by": null, "occurrences": 1},
        {"script": "boxes.kasset", "line": 1, "settings": {"width": 2}, "variant": null, "file": null, "by": 0, "occurrences": 6},
    ]);
    assert_eq!(given(&found), expected, "{:#}", found["sources"]);
    // Neither what is inside one, nor a part that no `:make` gave.
    let expected = [
        ("boxes", 0),
        ("boxes/box", 1),
        ("boxes/named", 1),
        ("boxes/moved", 1),
        ("boxes/turned", 1),
        ("boxes/mirrored", 1),
        ("boxes/shelf/copy", 1),
    ];
    assert_eq!(occurrences(&found), expected);
}

#[test]
fn a_source_inside_a_source_says_by_which() {
    let written = include_str!("../../../docs/assemblies.md");
    let mut blocks = written.split("```lua\n").skip(1);
    let street = blocks.find(|it| it.contains("-- street.kasset")).unwrap();
    let street = street.split("```").next().unwrap();
    // A lamp that is given back as it is, by a script that only says how high.
    let lamp = "\
local bulb = ka.model({ version = 1, make = function()
	return ka.part('bulb', { ka.box(0.1, 0.1, 0.1) })
end })
return ka.model({
	version = 1,
	settings = { ka.length('high', 1, { min = 1, max = 3 }) },
	make = function(s)
		return ka.part('lamp', { ka.box(0.1, s.high, 0.1), bulb:make():move(0, s.high, 0) })
	end,
})
";
    let high = "\
local lamp = require('./lamp.kasset')
return ka.model({ version = 1, make = function() return lamp:make({ high = 2 }) end })
";
    let room = "\
local high = require('./high.kasset')
return ka.model({ version = 1, make = function()
	return ka.part('room', { high:make():named('left'), high:make():move(2, 0, 0):named('right') })
end })
";
    let project = project(&[
        ("street.kasset", street),
        ("lamp.kasset", lamp),
        ("high.kasset", high),
        ("room.kasset", room),
    ]);
    let from = project.path();

    // The row is there twice, with five lamps in each.
    let found = inspected(from, &["street.kasset"]);
    let expected = json!([
        {"script": "street.kasset", "line": null, "settings": {}, "variant": null, "file": null, "by": null, "occurrences": 1},
        {"script": "street.kasset", "line": 16, "settings": {"lamps": 6}, "variant": null, "file": null, "by": 0, "occurrences": 2},
        {"script": "street.kasset", "line": 5, "settings": {}, "variant": null, "file": null, "by": 1, "occurrences": 10},
    ]);
    assert_eq!(given(&found), expected, "{:#}", found["sources"]);
    let all = occurrences(&found);
    assert_eq!(all.len(), 13);
    for (path, source) in [
        ("street/north", 1),
        ("street/north/lamp_1", 2),
        ("street/south/lamp_6", 2),
    ] {
        assert!(all.contains(&(path, source)), "{path}: {all:?}");
    }
    let report = text(&run(from, &["inspect", "street.kasset"]).stdout);
    let expected = "
made of (3)
  source            times  asked by          settings   not given
  street.kasset     1
  street.kasset:16  2      street.kasset     lamps = 6
  street.kasset:5   10     street.kasset:16

";
    assert!(report.contains(expected), "{report}");

    // The lamp that is given back as it is has no occurrence of its own, and is still said.
    let found = inspected(from, &["room.kasset"]);
    let expected = json!([
        {"script": "room.kasset", "line": null, "settings": {}, "variant": null, "file": null, "by": null, "occurrences": 1},
        {"script": "high.kasset", "line": null, "settings": {}, "variant": null, "file": null, "by": 0, "occurrences": 2},
        {"script": "lamp.kasset", "line": null, "settings": {"high": 2}, "variant": null, "file": null, "by": 1, "occurrences": 0},
        {"script": "lamp.kasset", "line": 1, "settings": {}, "variant": null, "file": null, "by": 2, "occurrences": 2},
    ]);
    assert_eq!(given(&found), expected, "{:#}", found["sources"]);
    let expected = [
        ("room", 0),
        ("room/left", 1),
        ("room/left/bulb", 3),
        ("room/right", 1),
        ("room/right/bulb", 3),
    ];
    assert_eq!(occurrences(&found), expected);
}

#[test]
fn two_occurrences_of_one_name_say_what_to_do() {
    let shop = "\
local stool = require('./stool.kasset')
local box = ka.model({ version = 1, make = function() return ka.part('box', { ka.box(1, 1, 1) }) end })
local foot = ka.part('foot', { ka.box(1, 1, 1) })
return ka.model({ version = 1, make = function()
	return ka.part('shop', {
		ka.part('stools', { stool:make(), stool:make({ feet = 3 }):move(2, 0, 0) }),
		ka.part('boxes', { box:make(), box:make():move(2, 0, 0), box:make():move(4, 0, 0) }),
		ka.part('both', { box:make():named('it'), stool:make():move(4, 0, 0):named('it') }),
		ka.part('mixed', { box:make():named('foot'), foot:move(2, 0, 0) }),
		ka.part('feet', { foot, foot:move(2, 0, 0) }),
		ka.part('apart', { box:make():named('left'), box:make():move(2, 0, 0):named('right') }),
	})
end })
";
    let project = project(&[("shop.kasset", shop), ("stool.kasset", CUSHIONED)]);
    let from = project.path();
    let expected = [
        (
            "shop/stools/stool",
            "2 occurrences of stool.kasset have this name here: give each its own with :named",
        ),
        (
            "shop/boxes/box",
            "3 occurrences of shop.kasset:2 have this name here: give each its own with :named",
        ),
        (
            "shop/both/it",
            "2 occurrences have this name here: give each its own with :named",
        ),
        // Of other parts, it is what it was.
        (
            "shop/mixed/foot",
            "2 parts have this name here: only their order tells them apart",
        ),
        (
            "shop/feet/foot",
            "2 parts have this name here: only their order tells them apart",
        ),
    ];
    let said = |model: &Value| {
        let findings = model["findings"].as_array().unwrap().iter();
        let same = findings.filter(|it| it["kind"] == "same_name");
        let word = |it: &Value, key: &str| it[key].as_str().unwrap().to_owned();
        let same = same.map(|it| (word(it, "object"), word(it, "message")));
        same.collect::<Vec<_>>()
    };
    let expected = expected.map(|(path, what)| (path.to_owned(), what.to_owned()));
    let output = run(from, &["validate", "shop.kasset", "--json"]);
    ended(&output, 0);
    assert_eq!(said(&document(&output)["models"][0]), expected);
    assert_eq!(said(&inspected(from, &["shop.kasset"])), expected);
}

#[test]
fn the_sources_follow_the_parts_that_a_variant_leaves() {
    let script = "\
local function box(high)
	return ka.part('box', { ka.box(1, high, 1) })
end
local low = ka.model({ version = 1, make = function() return box(1) end })
local high = ka.model({ version = 1, make = function() return box(2) end })
return ka.model({
	version = 1,
	settings = { ka.length('apart', 3, { min = 2, max = 9 }) },
	make = function(s)
		return ka.part('boxes', { low:make(), high:make():move(s.apart, 0, 0) })
	end,
})
";
    let project = project(&[("boxes.kasset", script), ("kassets.toml", "")]);
    let from = project.path();
    let mut one_less = changes(&[("apart", Given::Number(4.0))], &[]);
    let hidden = Settings {
        hidden: true,
        ..Settings::default()
    };
    one_less.put(Target::Object("boxes/box".into()), hidden);
    keep(from, "boxes.kasset", "One less", &one_less);

    let found = inspected(from, &["boxes.kasset"]);
    let all = [("boxes", 0), ("boxes/box", 1), ("boxes/box#2", 2)];
    assert_eq!(occurrences(&found), all);
    // The second box is the first one now, and is still the high one.
    let found = inspected(from, &["boxes.kasset", "--variant", "One less"]);
    let expected = json!([
        {"script": "boxes.kasset", "line": null, "settings": {"apart": 4}, "variant": null, "file": null, "by": null, "occurrences": 1},
        {"script": "boxes.kasset", "line": 5, "settings": {}, "variant": null, "file": null, "by": 0, "occurrences": 1},
    ]);
    assert_eq!(given(&found), expected, "{:#}", found["sources"]);
    assert_eq!(occurrences(&found), [("boxes", 0), ("boxes/box", 1)]);
    // Its name is its own again.
    assert_eq!(found["findings"], json!([]));
}

/// The names of the settings and their words count with the paths: 20 MB of them are too much.
#[test]
fn the_texts_of_the_settings_are_limited() {
    let script = "\
local word = string.rep('w', 100)
local settings, given = { ka.whole('at', 0) }, {}
for i = 0, 9 do
	local name = string.rep('n', 99) .. i
	table.insert(settings, ka.choice(name, 'none', { 'none', word }))
	given[name] = word
end
local point = ka.model({ version = 1, settings = settings, make = function() return ka.point('p') end })
return ka.model({ version = 1, make = function()
	local things = {}
	for i = 1, 10000 do
		given.at = i
		things[i] = point:make(given):named('p' .. i)
	end
	return ka.part('points', things)
end })
";
    let project = project(&[("points.kasset", script)]);
    let output = run(project.path(), &["inspect", "points.kasset", "--json"]);
    ended(&output, 1);
    assert_eq!(document(&output)["error"]["kind"], "too_large");
}

/// Two lamps, the first of them with this label.
fn lamps(label: &str) -> String {
    format!(
        "\
local iron = ka.material('iron', {{ tint = '#3a3d40' }})
local lamp = ka.model({{ version = 1, make = function()
	return ka.part('lamp', {{ ka.box(0.1, 1, 0.1):paint(iron) }})
end }})
return ka.model({{ version = 1, make = function()
	return ka.part('room', {{
		lamp:make():named('lamp_1', {{ label = '{label}' }}),
		lamp:make():move(2, 0, 0):named('lamp_2'),
	}})
end }})
"
    )
}

/// The parts that have a label, with it.
fn labels(found: &Value) -> Vec<(&str, &str)> {
    let parts = found["parts"].as_array().unwrap().iter();
    let own = parts.filter_map(|it| Some((it["path"].as_str()?, it["label"].as_str()?)));
    own.collect()
}

#[test]
fn a_new_label_keeps_the_changes() {
    let project = project(&[
        ("room.kasset", &lamps("Lamp by the door")),
        ("kassets.toml", ""),
    ]);
    let from = project.path();
    let tinted = changes(&[], &["room/lamp_1"]);
    keep(from, "room.kasset", "Blue", &tinted);
    let asked = ["room.kasset", "--variant", "Blue"];
    let before = inspected(from, &asked);
    assert_eq!(labels(&before), [("room/lamp_1", "Lamp by the door")]);
    let worn = |lamp: usize| &before["parts"][lamp]["materials"];
    assert_ne!(worn(1), worn(2));

    fs::write(from.join("room.kasset"), lamps("Lampe de l’entrée")).unwrap();
    let mut after = inspected(from, &asked);
    assert_eq!(labels(&after), [("room/lamp_1", "Lampe de l’entrée")]);
    assert_eq!(after["variants"][0]["lost"], json!([]));
    // Nothing else is said otherwise.
    after["parts"][1]["label"] = before["parts"][1]["label"].clone();
    assert_eq!(after, before);
}

#[test]
fn two_labels_may_be_the_same() {
    let script = "\
local lamp = ka.part('lamp', { ka.box(0.1, 1, 0.1) })
return ka.model({ version = 1, make = function()
	return ka.part('room', {
		lamp:named('lamp_1', { label = 'By the door' }),
		lamp:move(2, 0, 0):named('lamp_2', { label = 'By the door' }),
		lamp:move(4, 0, 0):named('lamp_3', { label = 'By the bed' }),
		lamp:move(6, 0, 0):named('lamp_4'),
	})
end })
";
    let project = project(&[("room.kasset", script)]);
    let found = inspected(project.path(), &["room.kasset"]);
    let expected = [
        ("room/lamp_1", "By the door"),
        ("room/lamp_2", "By the door"),
        ("room/lamp_3", "By the bed"),
    ];
    assert_eq!(labels(&found), expected);
    assert_eq!(found["parts"][4].get("label"), Some(&Value::Null));
    assert_eq!(found["findings"], json!([]));

    // One that is the same and says the same has no row. Another label is something to say.
    let report = text(&run(project.path(), &["inspect", "room.kasset"]).stdout);
    let expected = [
        "room 0",
        "lamp_1 \"By the door\" 12 ×4: lamp_2, lamp_3, lamp_4",
        "lamp_3 \"By the bed\" 12",
        "lamp_4 12",
    ];
    assert_eq!(rows_of_parts(&report)[2..], expected, "{report}");
}

#[test]
fn a_label_goes_with_its_name() {
    let script = "\
local lamp = ka.model({ version = 1, make = function()
	return ka.part('lamp', { ka.box(0.1, 1, 0.1) })
end })
local given = ka.model({ version = 1, make = function()
	return lamp:make():named('given', { label = 'Given' })
end })
return ka.model({ version = 1, make = function()
	local one = lamp:make():named('one', { label = 'First' })
	return ka.part('room', {
		one,
		ka.part('moved', { one:move(2, 0, 0) }),
		ka.part('turned', { one:turn('y', 90):move(4, 0, 0) }),
		ka.part('mirrored', { one:mirror('x'):move(6, 0, 0) }),
		one:named('other'):move(8, 0, 0),
		one:named('two', { label = 'Second' }):move(10, 0, 0),
		given:make():move(12, 0, 0),
		ka.point('plug'):named('plug', { label = 'Where it is plugged' }),
	})
end })
";
    let project = project(&[("room.kasset", script)]);
    let found = inspected(project.path(), &["room.kasset"]);
    // A copy that is named again is another one: the label of the first would lie.
    let expected = [
        ("room/one", "First"),
        ("room/moved/one", "First"),
        ("room/turned/one", "First"),
        ("room/mirrored/one", "First"),
        ("room/two", "Second"),
        ("room/given", "Given"),
        ("room/plug", "Where it is plugged"),
    ];
    assert_eq!(labels(&found), expected);
}

#[test]
fn a_label_follows_the_part_that_a_variant_leaves() {
    let script = "\
local lamp = ka.part('lamp', { ka.box(0.1, 1, 0.1) })
return ka.model({ version = 1, make = function()
	return ka.part('room', {
		lamp:named('lamp', { label = 'By the door' }),
		lamp:move(2, 0, 0):named('lamp', { label = 'By the bed' }),
	})
end })
";
    let project = project(&[("room.kasset", script), ("kassets.toml", "")]);
    let from = project.path();
    let hidden = Settings {
        hidden: true,
        ..Settings::default()
    };
    let mut one_less = Changes::default();
    one_less.put(Target::Object("room/lamp".into()), hidden);
    keep(from, "room.kasset", "One less", &one_less);
    let found = inspected(from, &["room.kasset", "--variant", "One less"]);
    assert_eq!(labels(&found), [("room/lamp", "By the bed")]);
}

/// One label of 900 bytes, on 20,000 parts.
#[test]
fn the_labels_count_with_the_paths() {
    let script = "\
return ka.model({ version = 1, make = function()
	local one = ka.point('p'):named('p', { label = string.rep('灯', 300) })
	return ka.part('points', table.create(20000, one))
end })
";
    let project = project(&[("points.kasset", script)]);
    let output = run(project.path(), &["inspect", "points.kasset", "--json"]);
    ended(&output, 1);
    let error = &document(&output)["error"];
    assert_eq!(error["kind"], "too_large", "{error}");
    let said = error["message"].as_str().unwrap();
    assert!(said.contains("labels"), "{said}");
}

const CRATE: &str = "return ka.model({ version = 1, make = function()
	return ka.part('crate', { ka.box(1, 1, 1) })
end })
";

#[test]
fn a_key_that_is_not_known_in_a_variant_of_a_script_is_said() {
    let green = "version = 1\nname = \"Green\"\nmodel = \"crate.kasset\"\n\n\
                 [[change]]\non = \"model\"\ntinte = \"#00ff00\"\n";
    let project = project(&[
        ("kassets.toml", ""),
        ("crate.kasset", CRATE),
        ("kassets/variants/green.toml", green),
    ]);
    let output = run(project.path(), &["validate", "crate.kasset"]);
    ended(&output, 0);
    let said = text(&output.stdout);
    let wanted = "kassets/variants/green.toml:7: \"tinte\" is not a setting of a change";
    assert!(said.contains(wanted), "{said}");
}

#[test]
fn a_file_above_the_opened_folder_is_refused_with_the_option_to_give() {
    let script = format!("local _ = require('../mats')\n{CRATE}");
    let project = project(&[("mats.luau", "return {}"), ("parts/crate.kasset", &script)]);
    let output = run(project.path(), &["validate", "parts/crate.kasset"]);
    ended(&output, 1);
    let said = text(&output.stdout) + &text(&output.stderr);
    let wanted = "\"../mats.luau\": it is outside the opened folder: open a folder that holds both, with --folder";
    assert!(said.contains(wanted), "{said}");
    let asked = ["validate", "parts/crate.kasset", "--folder", "."];
    ended(&run(project.path(), &asked), 0);
}

#[test]
fn inspect_says_where_each_part_is_in_the_model() {
    let script = "return ka.model({ version = 1, make = function()
	local pipe = ka.part('pipe', { ka.box(0.1, 0.1, 0.1), ka.point('out'):move(0, 0, 1) }):turn('y', 90):move(0.5, 2, 0)
	local tap = ka.part('tap', { ka.box(0.2, 0.1, 0.1), ka.point('in'):move(0, -0.1, 0) })
	return ka.part('yard', {
		pipe,
		tap:onto('in', pipe:point('out')),
		ka.part('post', { ka.box(0.1, 1, 0.1) }):mirror('x'):move(-1, 0, 0),
	})
end })";
    let project = project(&[("yard.kasset", script)]);
    let found = inspected(project.path(), &["yard.kasset"]);
    let parts = found["parts"].as_array().unwrap();
    let half = (0.5_f64.sqrt() * 1e6).round() / 1e6;
    let quarter = json!([0.0, half, 0.0, half]);
    let none = json!([0.0, 0.0, 0.0, 1.0]);
    for (path, position, rotation) in [
        ("yard", json!([0.0, 0.0, 0.0]), &none),
        ("yard/pipe", json!([0.5, 2.0, 0.0]), &quarter),
        ("yard/pipe/out", json!([1.5, 2.0, 0.0]), &quarter),
        ("yard/tap", json!([1.5, 2.1, 0.0]), &quarter),
        ("yard/tap/in", json!([1.5, 2.0, 0.0]), &quarter),
        // The mirror is in its shapes, not in its place.
        ("yard/post", json!([-1.0, 0.0, 0.0]), &none),
    ] {
        let part = parts.iter().find(|it| it["path"] == path).unwrap();
        assert_eq!(part["position"], position, "{path}");
        assert_eq!(&part["rotation"], rotation, "{path}");
        assert_eq!(part["scale"], json!([1.0, 1.0, 1.0]), "{path}");
    }

    // In text, those of the points alone.
    let output = run(project.path(), &["inspect", "yard.kasset"]);
    ended(&output, 0);
    let said = text(&output.stdout);
    let row = |name: &str| {
        let mut lines = said.lines();
        let row = lines.find(|line| line.trim_start().starts_with(name));
        row.unwrap_or_else(|| panic!("{name}: {said}"))
    };
    assert!(row("part ").ends_with("position"), "{said}");
    assert!(row("out ").ends_with("  1.5, 2, 0 m"), "{said}");
    assert!(row("in ").ends_with("  1.5, 2, 0 m"), "{said}");
    assert!(!row("tap ").contains(" m"), "{said}");
}

#[test]
fn inspect_lists_a_volume() {
    let script = "return ka.model({ version = 1, make = function()
	return ka.part('shelf', { ka.box(1, 0.1, 0.4), ka.volume('slot', 0.4, 0.3, 0.2):move(0.2, 0.3, 0),
		ka.volume('hook', ka.box(0.1, 0.1, 0.1)) })
end })";
    let project = project(&[("shelf.kasset", script)]);
    let found = inspected(project.path(), &["shelf.kasset"]);
    let parts = found["parts"].as_array().unwrap();
    let slot = parts.iter().find(|it| it["path"] == "shelf/slot").unwrap();
    assert_eq!(slot["volume"], json!([0.4, 0.3, 0.2]));
    assert_eq!(slot["volume_triangles"], Value::Null);
    assert_eq!(slot["triangles"], 0);
    // Another shape says its triangles, which are in no other count.
    let hook = parts.iter().find(|it| it["path"] == "shelf/hook").unwrap();
    assert_eq!(hook["volume"], json!([0.1, 0.1, 0.1]));
    assert_eq!(hook["volume_triangles"], 12);
    assert_eq!(
        (hook["triangles"].clone(), found["triangles"].clone()),
        (json!(0), json!(12))
    );
    let shelf = parts.iter().find(|it| it["path"] == "shelf").unwrap();
    assert_eq!(shelf["volume"], Value::Null);

    let output = run(project.path(), &["inspect", "shelf.kasset"]);
    ended(&output, 0);
    let said = text(&output.stdout);
    let row = said
        .lines()
        .find(|line| line.trim_start().starts_with("slot"));
    let row = row.unwrap_or_else(|| panic!("{said}"));
    assert!(row.contains("40 cm × 30 cm × 20 cm"), "{said}");
    let row = said
        .lines()
        .find(|line| line.trim_start().starts_with("hook"));
    let row = row.unwrap_or_else(|| panic!("{said}"));
    assert!(
        row.contains("10 cm × 10 cm × 10 cm, 12 triangles"),
        "{said}"
    );
}

#[test]
fn inspect_says_the_corners_of_a_convex_volume() {
    let script = "return ka.model({ version = 1, make = function()
	local tank = ka.turned({ { 0.5, 0 }, { 0.5, 1.2 } }, { sides = 16 }):divided(0.1)
	return ka.part('tank', { ka.volume('hull', tank, { convex = true }) })
end })";
    let project = project(&[("tank.kasset", script)]);
    let found = inspected(project.path(), &["tank.kasset"]);
    let parts = found["parts"].as_array().unwrap();
    let hull = parts.iter().find(|it| it["path"] == "tank/hull").unwrap();
    // The two rims, each face of 16 corners in triangles: 2 × 14, and 2 for each side.
    assert_eq!(hull["volume_triangles"], 60);
    assert_eq!(hull["volume_corners"], 32);
    let output = run(project.path(), &["inspect", "tank.kasset"]);
    ended(&output, 0);
    let said = text(&output.stdout);
    let row = said
        .lines()
        .find(|line| line.trim_start().starts_with("hull"));
    let row = row.unwrap_or_else(|| panic!("{said}"));
    assert!(row.contains(", 60 triangles, 32 corners"), "{said}");
}

/// A wheel that says what it is, and draws.
const WHEEL: &str = "return ka.model({ version = 1, kind = 'asset', make = function()\n\
                     return ka.part('wheel', { ka.box(0.1, 0.3, 0.3) })\n\
                     end })\n";

/// A yard of two wheels, which says `kind` on the line of its `ka.model`, the second one, and puts in
/// `things` what `more` says.
fn yard(kind: &str, more: &str) -> TempDir {
    let yard = format!(
        "local wheel = require('./wheel.kasset')\n\
         return ka.model({{ version = 1,{kind}\n\
         settings = {{ ka.switch('shed', false) }},\n\
         make = function(s)\n\
         local one = wheel:make()\n\
         local things = {{ one:named('wheel_1'), one:move(1, 0, 0):named('wheel_2') }}\n\
         {more}\n\
         return ka.part('yard', things)\n\
         end }})\n"
    );
    project(&[("yard.kasset", &yard), ("wheel.kasset", WHEEL)])
}

#[test]
fn an_assembly_that_draws_is_an_error() {
    // It draws a shed only when it is asked for.
    let shed = "if s.shed then table.insert(things, ka.part('shed', { ka.box(2, 2, 2) })) end";
    let project = yard(" kind = 'assembly',", shed);
    let from = project.path();

    let output = run(from, &["validate", "yard.kasset", "--json"]);
    ended(&output, 1);
    let found = document(&output);
    println!("{found:#}");
    let findings = json!([{
        "kind": "wrong_kind", "place": "yard.kasset:2", "count": 1,
        "message": "with shed = true, the model is said to be an assembly, and draws 1 part itself, \"yard/shed\": an assembly places models and draws nothing",
        "object": "yard/shed", "material": null, "limit": null, "conflict": null,
    }]);
    assert_eq!(found["models"][0]["findings"], findings);
    assert_eq!(found["counts"]["errors"], 1);

    // As it is written, it is right, and says what it is.
    let output = run(from, &["inspect", "yard.kasset", "--json"]);
    ended(&output, 0);
    let found = document(&output);
    assert_eq!(found["kind"], "assembly");
    assert_eq!(found["findings"], json!([]));
    let output = run(from, &["inspect", "wheel.kasset", "--json"]);
    assert_eq!(document(&output)["kind"], "asset");
}

#[test]
fn an_export_is_the_same_whatever_the_kind() {
    let glb = |kind: &str| {
        let shed = "table.insert(things, ka.part('shed', { ka.box(2, 2, 2) }))";
        let project = yard(kind, shed);
        ended(&run(project.path(), &["export", "yard.kasset"]), 0);
        fs::read(project.path().join("yard.glb")).unwrap()
    };
    let said_nothing = glb("");
    // Wrong or right, the word loses nothing.
    assert_eq!(glb(" kind = 'assembly',"), said_nothing);
    assert_eq!(glb(" kind = 'asset',"), said_nothing);
}

#[test]
fn standalone_changes_nothing_of_the_files() {
    for file in ["yard.glb", "yard.fbx"] {
        let written = |standalone: &str| {
            let project = yard(standalone, "");
            let args = ["export", "yard.kasset", "--to", file];
            ended(&run(project.path(), &args), 0);
            fs::read(project.path().join(file)).unwrap()
        };
        let said_nothing = written("");
        for standalone in [" standalone = true,", " standalone = false,"] {
            let is_same = written(standalone) == said_nothing;
            assert!(is_same, "{file}:{standalone}");
        }
    }
}

/// A barrier whose arm a setting raises, with two movements along it.
const BARRIER: &str = r#"return ka.model({
	version = 1,
	settings = { ka.angle("open", 0, { min = 0, max = 90 }) },
	motions = {
		ka.motion("raise", "open", 0, 90, { seconds = 2 }),
		ka.motion("lower", "open", 90, 0, { seconds = 3 }),
	},
	make = function(s)
		local arm = ka.part("arm", { ka.box(2, 0.05, 0.05):move(1, 0, 0) }):turn("z", s.open)
		return ka.part("barrier", { ka.part("post", { ka.box(0.1, 1, 0.1) }), arm:move(0, 1, 0) })
	end,
})
"#;

#[test]
fn inspect_lists_the_movements_and_notes_them_when_asked() {
    let folder = TempDir::new().unwrap();
    fs::write(folder.path().join("barrier.kasset"), BARRIER).unwrap();
    let output = run(folder.path(), &["inspect", "barrier.kasset"]);
    ended(&output, 0);
    let report = text(&output.stdout);
    let said = report.split("\n\n").find(|it| it.starts_with("movements"));
    let wanted = "movements (2)\n  raise  open from 0 to 90  2 s\n  lower  open from 90 to 0  3 s";
    assert_eq!(said, Some(wanted), "{report}");

    let output = run(folder.path(), &["inspect", "barrier.kasset", "--json"]);
    ended(&output, 0);
    let motions = document(&output)["motions"].clone();
    let raise = json!({ "name": "raise", "setting": "open", "from": 0.0, "to": 90.0, "seconds": 2.0, "noted": null });
    assert_eq!(motions[0], raise);
    assert_eq!(motions[1]["name"], "lower");

    let output = run(
        folder.path(),
        &["inspect", "barrier.kasset", "--motions", "--json"],
    );
    ended(&output, 0);
    let noted = document(&output)["motions"][0]["noted"].clone();
    assert_eq!(noted["parts"], json!(["barrier/arm"]));
    assert_eq!(noted["error"], Value::Null);
    assert!(noted["moments"].as_u64().unwrap() >= 5, "{noted}");
    let report = text(&run(folder.path(), &["inspect", "barrier.kasset", "--motions"]).stdout);
    assert!(
        report.contains("  raise  open from 0 to 90  2 s  1 part in "),
        "{report}"
    );
    ended(&run(folder.path(), &["validate", "barrier.kasset"]), 0);
}

#[test]
fn a_movement_that_a_build_leaves_out_is_said_where_one_is_asked_for() {
    let door = "return ka.model({ version = 1, settings = { ka.angle('open', 0, { min = 0, max = 90 }) }, make = function(s)
	local leaf = ka.part('leaf', { ka.box(0.8, 2, 0.04):move(0.4, 1, 0) })
	return ka.part('door', { ka.part('frame', { ka.box(0.1, 2, 0.1) }), leaf:turn('y', -s.open) })
end })
";
    let yard = |door: &str| {
        format!(
            "local door = require('./door.kasset')
return ka.model({{
	version = 1,
	settings = {{ ka.angle('open', 0, {{ min = 0, max = 90 }}) }},
	motions = {{ ka.motion('open', 'open', 0, 90, {{ seconds = 1 }}) }},
	make = function(s) return ka.part('yard', {{ {door} }}) end,
}})
"
        )
    };
    let inside = yard("door:make({ open = s.open }), door:make({ open = s.open }):move(2, 0, 0)");
    let project = project(&[("door.kasset", door), ("yard.kasset", &inside)]);
    let put = |name: &str, content: &str| fs::write(project.path().join(name), content).unwrap();
    let left_out = || {
        let validated = run(project.path(), &["validate", "yard.kasset", "--json"]);
        ended(&validated, 0);
        let validated = document(&validated)["models"][0]["findings"].clone();
        let noted = ["inspect", "yard.kasset", "--motions", "--json"];
        let noted = document(&run(project.path(), &noted))["findings"].clone();
        [validated, noted].map(|findings| {
            let findings = findings.as_array().unwrap().iter();
            let of_it = findings.filter(|it| it["kind"] == "motion_left_out");
            of_it.cloned().collect::<Vec<Value>>()
        })
    };
    for no_build in ["", "[engine.models]\n\"door.kasset\" = \"never\"\n"] {
        put("kassets.toml", no_build);
        assert!(left_out().iter().all(Vec::is_empty), "{no_build}");
    }
    put(
        "kassets.toml",
        "[engine.models]\n\"yard.kasset\" = \"always\"\n",
    );
    for said in left_out() {
        assert_eq!(said.len(), 1, "{said:?}");
        assert_eq!(said[0]["object"], "yard/door/leaf");
        let message = said[0]["message"].as_str().unwrap();
        let wanted = "the movement open moves yard/door/leaf and 1 more, in a model that is placed";
        assert!(message.starts_with(wanted), "{message}");
    }

    // A door that turns whole is moved by the yard, and is in the build.
    put(
        "yard.kasset",
        &yard("door:make():turn('y', -s.open):move(1, 0, 0)"),
    );
    assert!(left_out().iter().all(Vec::is_empty));
}

#[test]
fn validate_says_a_movement_that_changes_a_shape() {
    let folder = TempDir::new().unwrap();
    let post = "ka.box(0.1, 1, 0.1)";
    let broken = BARRIER.replace(post, "ka.box(0.1, 1 + s.open / 100, 0.1)");
    fs::write(folder.path().join("barrier.kasset"), broken).unwrap();
    let output = run(folder.path(), &["validate", "barrier.kasset"]);
    ended(&output, 1);
    let said = text(&output.stdout) + &text(&output.stderr);
    let wanted = "the movement raise changes the shape of barrier/post at open = 22.5";
    assert!(said.contains(wanted), "{said}");
    let output = run(
        folder.path(),
        &["inspect", "barrier.kasset", "--motions", "--json"],
    );
    let noted = document(&output)["motions"][0]["noted"].clone();
    assert_eq!(noted["error"], wanted);
}
