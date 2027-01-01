//! `ka variants`: the variants of a project, from the command line.

#[allow(dead_code)]
mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

use kassets_core::changes::{Changes, Said, Settings, Target, Tint};
use kassets_core::trials::{TrialError, Trials};
use kassets_core::variants::{Variant, Variants};
use kassets_core::{Folder, state};
use serde_json::{Value, json};
use tempfile::TempDir;

use common::{command, document, gltf, text};

/// A project with two models, and a home where the trials are.
struct Project {
    folder: TempDir,
    home: TempDir,
}

impl Project {
    fn new() -> Self {
        let project = Self {
            folder: TempDir::new().unwrap(),
            home: TempDir::new().unwrap(),
        };
        let model = gltf(json!([{"name": "thing", "mesh": 0}]), json!({}));
        fs::create_dir(project.path("seats")).unwrap();
        fs::write(project.path("seats/chair.gltf"), &model).unwrap();
        fs::write(project.path("table.gltf"), &model).unwrap();
        fs::create_dir_all(project.path("kassets/variants")).unwrap();
        project
    }

    fn path(&self, name: &str) -> PathBuf {
        fs::canonicalize(self.folder.path()).unwrap().join(name)
    }

    fn opened(&self) -> Folder {
        Folder::open(&self.path("")).unwrap()
    }

    fn keep(&self, model: &str, name: &str) -> Variant {
        let mut changes = Changes::default();
        let settings = Settings {
            tint: Some(Said::To(Tint([1, 2, 3]))),
            ..Settings::default()
        };
        changes.put(Target::Model, settings);
        let variants = Variants::of(&self.opened()).unwrap();
        variants.keep(&self.path(model), name, &changes).unwrap()
    }

    fn run(&self, args: &[&str]) -> Output {
        let binary = Path::new(env!("CARGO_BIN_EXE_kassets"));
        let mut command = command(binary, &self.path(""), &self.home);
        let output = command.arg("variants").args(args).output();
        output.expect("kassets starts")
    }

    /// What the command says, once it did what was asked.
    fn said(&self, args: &[&str]) -> String {
        let output = self.run(args);
        assert_eq!(output.stderr, b"", "{args:?}: {}", text(&output.stderr));
        assert_eq!(output.status.code(), Some(0), "{args:?}");
        text(&output.stdout)
    }

    fn told(&self, args: &[&str]) -> Value {
        document(&self.run(&[args, &["--json"]].concat()))
    }

    /// Why the command is refused, with this code. Nothing is written.
    fn refused(&self, args: &[&str], code: i32) -> String {
        let before = self.files();
        let output = self.run(args);
        let why = text(&output.stderr);
        assert_eq!(output.status.code(), Some(code), "{args:?}: {why}");
        assert_eq!(output.stdout, b"", "{args:?}");
        assert_eq!(self.files(), before, "{args:?}");
        why
    }

    /// The files of the variants, and what they hold.
    fn files(&self) -> Vec<(String, String)> {
        let entries = fs::read_dir(self.path("kassets/variants")).unwrap();
        let entries = entries.map(|entry| {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_str().unwrap().to_owned();
            (name, fs::read_to_string(path).unwrap())
        });
        let mut entries: Vec<_> = entries.collect();
        entries.sort();
        entries
    }
}

/// The columns of each line, whatever their width.
fn words(text: &str) -> Vec<String> {
    let line = |line: &str| line.split_whitespace().collect::<Vec<_>>().join(" ");
    text.lines().map(line).collect()
}

#[test]
fn the_variants_are_listed_by_model() {
    let project = Project::new();
    assert_eq!(project.said(&[]), "no variant is kept\n");
    let empty = json!({
        "version": 1, "error": null, "folder": "kassets/variants", "variants": [], "unread": [],
        "complete": true,
    });
    assert_eq!(project.told(&[]), empty);

    let red = project.keep("table.gltf", "Red").file;
    let blue = project.keep("seats/chair.gltf", "Blue").file;
    let green = project.keep("seats/chair.gltf", "Green").file;
    assert_eq!(
        words(&project.said(&[])),
        [
            format!("seats/chair.gltf Blue {blue}.toml"),
            format!("seats/chair.gltf Green {green}.toml"),
            format!("table.gltf Red {red}.toml"),
        ]
    );
    // One whose model is gone is still there, and so is what is not understood.
    fs::remove_file(project.path("table.gltf")).unwrap();
    let broken = project.path("kassets/variants/broken.toml");
    fs::write(broken, "<<<<<<< HEAD\n").unwrap();
    let output = project.run(&[]);
    assert_eq!(output.status.code(), Some(0));
    assert!(text(&output.stderr).contains("broken.toml"));
    let last = words(&text(&output.stdout)).remove(2);
    assert_eq!(
        last,
        format!("table.gltf Red {red}.toml the model is not there")
    );
    let found = project.told(&[]);
    let gone = json!({
        "model": "table.gltf", "name": "Red", "file": format!("{red}.toml"), "is_there": false,
    });
    assert_eq!(found["variants"][2], gone);
    assert_eq!(found["unread"][0]["file"], "kassets/variants/broken.toml");
}

#[test]
fn a_variant_is_renamed_duplicated_and_deleted() {
    let project = Project::new();
    let file = project.keep("seats/chair.gltf", "Blue").file + ".toml";
    project.keep("table.gltf", "Red");
    let before = project.files();

    let row = |name: &str, file: &str| format!("seats/chair.gltf {name} {file}");
    let renamed = words(&project.said(&["rename", "Blue", "Sea"]));
    let written = format!("written: kassets/variants/{file}");
    assert_eq!(renamed, [row("Sea", &file), written]);
    let blue = before.iter().find(|(name, _)| *name == file).unwrap();
    let now = project.files();
    let sea = now.iter().find(|(name, _)| *name == file).unwrap();
    assert_eq!(sea.1, blue.1.replace("\"Blue\"", "\"Sea\""));
    assert_eq!(
        project.said(&["rename", "Sea", "Sea"]),
        "nothing to change\n"
    );

    // Without a name, a copy has the next one that is free.
    for (args, name) in [
        (&["duplicate", "Sea"][..], "Sea 2"),
        (&["duplicate", "Sea 2"], "Sea 3"),
        (&["duplicate", &file, "Lake"], "Lake"),
    ] {
        let told = project.told(args);
        assert_eq!(told["action"], "written");
        assert_eq!(told["variant"]["name"], name);
        assert_eq!(told["variant"]["model"], "seats/chair.gltf");
        let copy = told["variant"]["file"].as_str().unwrap();
        assert_eq!(told["file"], format!("kassets/variants/{copy}"));
        let files = project.files();
        let (_, copied) = files.iter().find(|(name, _)| name == copy).unwrap();
        assert_eq!(*copied, sea.1.replace("\"Sea\"", &format!("\"{name}\"")));
    }
    assert_eq!(project.files().len(), 5);

    let deleted = words(&project.said(&["delete", "Sea"]));
    let removed = format!("removed: kassets/variants/{file}");
    assert_eq!(deleted, [row("Sea", &file), removed]);
    assert!(project.files().iter().all(|(name, _)| *name != file));
    let told = project.told(&["delete", "Lake"]);
    assert_eq!(told["action"], "removed");
    assert_eq!(told["variants"].as_array().unwrap().len(), 3);
}

#[test]
fn a_name_that_another_variant_of_the_model_has_is_refused() {
    let project = Project::new();
    project.keep("seats/chair.gltf", "Blue");
    let red = project.keep("seats/chair.gltf", "Red").file;
    let of_table = project.keep("table.gltf", "Blue").file;
    for args in [
        &["rename", "Red", "blue"][..],
        &["duplicate", "Red", "BLUE"],
        &["duplicate", "Red", "Red"],
        &["rename", "Red", " "],
        &["rename", "Green", "Sea"],
        &["delete", "Green"],
    ] {
        project.refused(args, 2);
    }
    // Two models may each have a `Blue`: which one is meant is to be said.
    let why = project.refused(&["delete", "Blue"], 2);
    assert!(why.contains(&format!("{of_table}.toml")), "{why}");
    assert!(why.contains("table.gltf"), "{why}");
    project.said(&["rename", &format!("{of_table}.toml"), "Red"]);
    project.said(&["delete", &red]);

    let broken = project.path("kassets/variants/broken.toml");
    fs::write(broken, "<<<<<<< HEAD\n").unwrap();
    project.refused(&["delete", "broken.toml"], 3);
}

#[test]
fn what_was_tried_on_a_deleted_variant_is_said() {
    let project = Project::new();
    let variant = project.keep("table.gltf", "Blue");
    let state = state::path(Some(project.home.path().as_os_str()), None).unwrap();
    let trials = Trials::beside(&state);
    let trial = trials.open_on(&project.opened(), &variant).unwrap();
    trial.file.give(Changes::default());
    trial.file.write().unwrap();

    let output = project.run(&["delete", "Blue"]);
    assert_eq!(output.status.code(), Some(0));
    let said = text(&output.stderr);
    assert!(said.contains("tried"), "{said}");
    // It waits for its variant.
    let left = trials.list(&project.opened()).unwrap();
    assert_eq!(left.models.len(), 1);
}

#[test]
fn what_a_part_had_is_given_to_another() {
    let project = Project::new();
    let given = |object: &str| {
        let mut changes = Changes::default();
        let settings = Settings {
            tint: Some(Said::To(Tint([1, 2, 3]))),
            ..Settings::default()
        };
        changes.put(Target::Object(object.to_owned()), settings);
        changes
    };
    let variants = Variants::of(&project.opened()).unwrap();
    let table = project.path("table.gltf");
    let blue = variants.keep(&table, "Blue", &given("top")).unwrap();
    let red = variants.keep(&table, "Red", &given("top")).unwrap();
    let before = project.files();

    let part = ["give", "table.gltf", "--object", "top", "thing"];
    let told = project.told(&part);
    assert_eq!(told["action"], "written");
    assert_eq!(told["model"], "table.gltf");
    assert_eq!(told["files"].as_array().unwrap().len(), 2);
    assert_eq!((&told["trials"], &told["left"]), (&json!(0), &json!([])));
    for variant in [&blue, &red] {
        let now = variants.open(&variant.file).unwrap();
        assert_eq!(now.changes, given("thing"));
    }
    assert_ne!(project.files(), before);
    // Nothing says it any more.
    assert_eq!(words(&project.said(&part)), ["nothing to change"]);

    let why = project.refused(&["give", "table.gltf", "--object", "thing", "thing"], 2);
    assert!(why.contains("it has object `thing`"), "{why}");
    let why = project.refused(&["give", "table.gltf", "--object", "top", "leg"], 2);
    assert!(why.contains("does not have object `leg`"), "{why}");
}

#[test]
fn the_variants_of_a_model_that_is_gone_are_given() {
    let project = Project::new();
    let blue = project.keep("seats/chair.gltf", "Blue");
    let why = project.refused(&["give", "seats/chair.gltf"], 2);
    assert!(why.contains("it is there"), "{why}");

    // The other model of the project is the same: nobody can tell which one it is.
    let moved = project.path("stool.gltf");
    fs::rename(project.path("seats/chair.gltf"), &moved).unwrap();
    let why = project.refused(&["give", "seats/chair.gltf"], 2);
    assert!(why.contains("2 models are the same"), "{why}");
    assert!(why.contains("stool.gltf or table.gltf"), "{why}");
    let other = gltf(json!([{"name": "other", "mesh": 0}]), json!({}));
    fs::write(project.path("table.gltf"), &other).unwrap();

    let said = project.said(&["give", "seats/chair.gltf"]);
    let file = format!("written: kassets/variants/{}.toml", blue.file);
    assert_eq!(words(&said), ["stool.gltf: 1 variant", &file]);
    let variants = Variants::of(&project.opened()).unwrap();
    assert_eq!(variants.open(&blue.file).unwrap().model, moved);

    // Any other one takes them when it is named, and what is tried with them.
    let trials = Trials::beside(&state::path(Some(project.home.path().as_os_str()), None).unwrap());
    let trial = trials.open(&project.opened(), &moved).unwrap();
    trial.file.give(blue.changes.clone());
    trial.file.write().unwrap();
    fs::remove_file(&moved).unwrap();
    let why = project.refused(&["give", "stool.gltf"], 2);
    assert!(why.contains("no model of the project is the same"), "{why}");
    let told = project.told(&["give", "stool.gltf", "table.gltf"]);
    assert_eq!(
        (&told["trials"], &told["has_stayed"]),
        (&json!(1), &json!(false))
    );
    assert_eq!(told["variants"][0]["model"], "table.gltf");
    assert_eq!(told["variants"][0]["is_there"], true);
}

impl Project {
    fn trials(&self) -> Trials {
        let state = state::path(Some(self.home.path().as_os_str()), None);
        Trials::beside(&state.unwrap())
    }

    /// Tries this on a model, as a window writes it.
    fn tries(&self, model: &str, changes: &Changes) {
        let opened = self.trials().open(&self.opened(), &self.path(model));
        let file = opened.unwrap().file;
        file.give(changes.clone());
        file.write().unwrap();
    }

    fn tried(&self, model: &str) -> Changes {
        let opened = self.trials().open(&self.opened(), &self.path(model));
        opened.unwrap().changes
    }
}

fn tinted(tint: [u8; 3]) -> Changes {
    let mut changes = Changes::default();
    let settings = Settings {
        tint: Some(Said::To(Tint(tint))),
        ..Settings::default()
    };
    changes.put(Target::Model, settings);
    changes
}

#[test]
fn what_is_tried_is_kept_under_a_name_by_a_command() {
    let project = Project::new();
    let why = project.refused(&["keep", "table.gltf", "Red"], 2);
    assert!(why.contains("nothing is tried on it"), "{why}");
    project.tries("table.gltf", &tinted([1, 2, 3]));
    let why = project.refused(&["keep", "table.gltf"], 2);
    assert!(why.contains("give the name"), "{why}");

    let said = words(&project.said(&["keep", "table.gltf", "Red"]));
    let variants = Variants::of(&project.opened()).unwrap();
    let red = &variants.list().unwrap().variants[0];
    let file = format!("{}.toml", red.file);
    assert_eq!(
        said,
        [
            format!("table.gltf Red {file}"),
            format!("written: kassets/variants/{file}"),
        ]
    );
    assert_eq!(variants.open(&red.file).unwrap().changes, tinted([1, 2, 3]));
    // The model is as opened again, and nothing is tried any more.
    assert!(project.tried("table.gltf").is_empty());
    assert!(
        project
            .trials()
            .list(&project.opened())
            .unwrap()
            .models
            .is_empty()
    );

    // A name that the model has already, whatever its case, is written over when it is asked.
    project.tries("table.gltf", &tinted([4, 5, 6]));
    let why = project.refused(&["keep", "table.gltf", "red"], 2);
    assert!(why.contains("--replace"), "{why}");
    let told = project.told(&["keep", "table.gltf", "red", "--replace"]);
    assert_eq!(
        (&told["action"], &told["file"]),
        (
            &json!("written"),
            &json!(format!("kassets/variants/{file}"))
        )
    );
    assert_eq!(told["variant"]["name"], "Red");
    assert_eq!(variants.open(&red.file).unwrap().changes, tinted([4, 5, 6]));
    assert!(project.tried("table.gltf").is_empty());

    // What is tried on a variant goes over it without a name, and in another one with a name.
    let red = variants.open(&red.file).unwrap();
    let on_red = project.trials().open_on(&project.opened(), &red).unwrap();
    on_red.file.give(tinted([7, 8, 9]));
    on_red.file.write().unwrap();
    project.said(&["keep", "table.gltf", "--variant", "Red"]);
    let red = variants.open(&red.file).unwrap();
    assert_eq!(red.changes, tinted([7, 8, 9]));
    let on_red = project.trials().open_on(&project.opened(), &red).unwrap();
    assert_eq!(on_red.changes, red.changes);
    let why = project.refused(&["keep", "table.gltf", "--variant", "Red"], 2);
    assert!(
        why.contains("nothing is tried on its variant `Red`"),
        "{why}"
    );
    assert!(
        project
            .trials()
            .list(&project.opened())
            .unwrap()
            .models
            .is_empty()
    );
}

#[test]
fn what_is_tried_is_given_up_by_a_command_that_says_what_it_was() {
    let project = Project::new();
    assert_eq!(
        project.said(&["reset", "table.gltf"]),
        "nothing is tried on it\n"
    );
    project.tries("table.gltf", &tinted([1, 2, 3]));

    // Said, and not done.
    let said = project.said(&["reset", "table.gltf", "--check"]);
    assert_eq!(said, "to give up: the model: tint #010203\n");
    assert_eq!(project.tried("table.gltf"), tinted([1, 2, 3]));
    let said = project.said(&["reset", "table.gltf"]);
    assert_eq!(said, "given up: the model: tint #010203\n");
    assert!(
        project
            .trials()
            .list(&project.opened())
            .unwrap()
            .models
            .is_empty()
    );
    let told = project.told(&["reset", "table.gltf"]);
    assert_eq!(
        (
            &told["action"],
            &told["model"],
            &told["variant"],
            &told["tried"]
        ),
        (
            &json!("unchanged"),
            &json!("table.gltf"),
            &json!(null),
            &json!([])
        )
    );

    // On a variant, what it says itself is not given up.
    let blue = project.keep("table.gltf", "Blue");
    let mut changes = blue.changes.clone();
    let hidden = Settings {
        hidden: true,
        ..Settings::default()
    };
    changes.put(Target::Object("thing".to_owned()), hidden);
    let on_blue = project.trials().open_on(&project.opened(), &blue).unwrap();
    on_blue.file.give(changes);
    on_blue.file.write().unwrap();
    let told = project.told(&["reset", "table.gltf", "--variant", "Blue"]);
    assert_eq!(told["action"], "given_up");
    assert_eq!(told["variant"], format!("{}.toml", blue.file));
    assert_eq!(told["tried"], json!(["object `thing`: hidden"]));
    assert!(
        project
            .trials()
            .list(&project.opened())
            .unwrap()
            .models
            .is_empty()
    );
}

/// A window holds what is tried in its memory, and writes it a moment after each gesture.
#[test]
fn a_window_that_holds_the_trial_is_told_that_it_was_given_up() {
    let project = Project::new();
    let window = project
        .trials()
        .open(&project.opened(), &project.path("table.gltf"));
    let window = window.unwrap().file;
    window.give(tinted([1, 2, 3]));
    window.write().unwrap();
    // What the window wrote last is what is given up.
    window.give(tinted([4, 5, 6]));
    window.write().unwrap();
    let said = project.said(&["reset", "table.gltf"]);
    assert_eq!(said, "given up: the model: tint #040506\n");

    // Its next write is refused, as when another window wrote, until the person chooses.
    window.give(tinted([7, 8, 9]));
    assert!(matches!(window.write(), Err(TrialError::Changed)));
    assert!(project.tried("table.gltf").is_empty());
    window.write_over().unwrap();
    assert_eq!(project.tried("table.gltf"), tinted([7, 8, 9]));
}
