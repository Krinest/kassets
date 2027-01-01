//! `ka variants`: the variants of a project, from the command line.

#[allow(dead_code)]
mod common;

use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Output;

use kassets_core::changes::text::read_zone;
use kassets_core::changes::{
    Changes, Choices, Given, Layer, LayerId, Layers, Mask, PieceTried, Said, Settings, Share,
    Target, Tint, Trial, Worn,
};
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
fn a_variant_is_renamed_by_its_name_without_accents() {
    let project = Project::new();
    project.keep("table.gltf", "Tall");
    let lock = project.keep("table.gltf", "Écluse").file + ".toml";

    let told = project.told(&["rename", "ecluse", "Écluse haute"]);
    assert_eq!(told["action"], "written");
    assert_eq!(told["variant"]["file"], lock.as_str());
    let told = project.told(&["duplicate", "ECLUSE HAUTE", "Bief"]);
    assert_eq!(told["variant"]["name"], "Bief");
    let told = project.told(&["delete", "ecluse haute"]);
    assert_eq!(told["action"], "removed");
    assert!(project.files().iter().all(|(name, _)| *name != lock));
    let why = project.refused(&["delete", "ecluse"], 2);
    assert!(why.contains("no variant is `ecluse`"), "{why}");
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

/// Something else wrote the variant while something was tried on it: naming it again does not write over it.
#[test]
fn a_variant_changed_by_something_else_is_not_written_over_by_its_own_name() {
    let project = Project::new();
    let red = project.keep("table.gltf", "Red");
    let on_red = project.trials().open_on(&project.opened(), &red).unwrap();
    on_red.file.give(tinted([7, 8, 9]));
    on_red.file.write().unwrap();
    let variants = Variants::of(&project.opened()).unwrap();
    variants.keep_over(&red, &tinted([4, 5, 6])).unwrap();

    let why = project.refused(&["keep", "table.gltf", "--variant", "Red"], 2);
    assert!(why.contains("changed by something else"), "{why}");
    let why = project.refused(
        &["keep", "table.gltf", "Red", "--variant", "Red", "--replace"],
        2,
    );
    assert!(why.contains("changed by something else"), "{why}");
    let red = variants.open(&red.file).unwrap();
    assert_eq!(red.changes, tinted([4, 5, 6]));
}

/// One layer, `dirt`, over the whole model, of this tint.
fn layered(tint: [u8; 3]) -> Changes {
    let dirt = Layer {
        id: LayerId::new(1).unwrap(),
        name: "dirt".into(),
        strength: Share::new(0.5).unwrap(),
        mask: Mask::Everywhere,
        settings: Settings {
            tint: Some(Said::To(Tint(tint))),
            ..Settings::default()
        },
    };
    let mut changes = Changes::default();
    let layers = Layers {
        list: vec![dirt],
        without: BTreeSet::new(),
    };
    changes.put_layers(Target::Model, layers);
    changes
}

/// Impossible to do again from a count of layers: the layer is said by its name, with what changed.
#[test]
fn a_layer_tried_on_a_variant_is_said_when_it_is_given_up() {
    let project = Project::new();
    let variants = Variants::of(&project.opened()).unwrap();
    let table = project.path("table.gltf");
    let blue = variants.keep(&table, "Blue", &layered([1, 2, 3])).unwrap();
    let on_blue = project.trials().open_on(&project.opened(), &blue).unwrap();
    on_blue.file.give(layered([4, 5, 6]));
    on_blue.file.write().unwrap();

    let said = project.said(&["reset", "table.gltf", "--variant", "Blue", "--check"]);
    assert_eq!(said, "to give up: the model: layer `dirt`: tint #040506\n");
    let told = project.told(&["reset", "table.gltf", "--variant", "Blue"]);
    assert_eq!(told["action"], "given_up");
    assert_eq!(
        told["tried"],
        json!(["the model: layer `dirt`: tint #040506"])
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

/// What the variant says and the trial still says is not given up: only what is added, and what is taken away.
#[test]
fn a_setting_added_where_the_variant_says_one_is_said_alone() {
    let project = Project::new();
    let blue = project.keep("table.gltf", "Blue");
    let rough = Some(Said::To(Share::new(0.5).unwrap()));
    let mut changes = blue.changes.clone();
    let mut settings = changes.get(&Target::Model);
    settings.roughness = rough;
    changes.put(Target::Model, settings);
    let on_blue = project.trials().open_on(&project.opened(), &blue).unwrap();
    on_blue.file.give(changes);
    on_blue.file.write().unwrap();
    let check = ["reset", "table.gltf", "--variant", "Blue", "--check"];
    let told = project.told(&check);
    assert_eq!(told["tried"], json!(["the model: roughness 0.5"]));

    let mut changes = Changes::default();
    let settings = Settings {
        roughness: rough,
        ..Settings::default()
    };
    changes.put(Target::Model, settings);
    on_blue.file.give(changes);
    on_blue.file.write().unwrap();
    let told = project.told(&check);
    assert_eq!(
        told["tried"],
        json!([
            "the model: roughness 0.5",
            "without the model: tint #010203"
        ])
    );
}

/// What is tried on a variant would stay, on what it said before: it is ended first.
#[test]
fn a_variant_with_its_own_trial_is_not_replaced_from_another() {
    let project = Project::new();
    let red = project.keep("table.gltf", "Red");
    let on_red = project.trials().open_on(&project.opened(), &red).unwrap();
    on_red.file.give(tinted([7, 8, 9]));
    on_red.file.write().unwrap();
    project.tries("table.gltf", &tinted([4, 5, 6]));

    let why = project.refused(&["keep", "table.gltf", "Red", "--replace"], 2);
    assert!(
        why.contains("something is tried on its variant `Red` too"),
        "{why}"
    );
    let reset = format!("ka variants reset table.gltf --variant {}.toml", red.file);
    assert!(why.lines().any(|it| it.ends_with(&reset)), "{why}");
    assert_eq!(project.tried("table.gltf"), tinted([4, 5, 6]));
    let on_red = project.trials().open_on(&project.opened(), &red).unwrap();
    assert_eq!(on_red.changes, tinted([7, 8, 9]));
}

const LAMP: &str = "\
return ka.model({
	version = 1,
	settings = { ka.length('high', 3, { min = 2, max = 6 }) },
	make = function(s)
		return ka.part('lamp', { ka.box(0.4, s.high, 0.4):move(0, s.high / 2, 0) })
	end,
})
";

/// Two lamps, each a piece of the assembly.
const YARD: &str = "\
local lamp = require('./lamp.kasset')
return ka.model({
	version = 1,
	settings = { ka.length('high', 3, { min = 2, max = 6 }) },
	make = function(s)
		local one = lamp:make({ high = s.high })
		return ka.part('yard', { one:move(-2, 0, 0):named('lamp_1'), one:move(2, 0, 0):named('lamp_2') })
	end,
})
";

impl Project {
    /// `yard.kasset` and its lamps.
    fn with_yard(&self) {
        fs::write(self.path("lamp.kasset"), LAMP).unwrap();
        fs::write(self.path("yard.kasset"), YARD).unwrap();
    }

    fn trials_folder(&self) -> PathBuf {
        let state = state::path(Some(self.home.path().as_os_str()), None).unwrap();
        state.with_file_name("trials")
    }

    /// The files of the trials.
    fn trial_files(&self) -> Vec<PathBuf> {
        let entries = fs::read_dir(self.trials_folder()).unwrap();
        let paths = entries.map(|entry| entry.unwrap().path());
        let paths = paths.filter(|path| path.extension().is_some_and(|it| it == "toml"));
        paths.collect()
    }
}

/// `high` of the assembly, and `high` of its second lamp alone.
fn higher(yard: f64, lamp: Option<f64>) -> Changes {
    let mut changes = Changes::default();
    let mut choices = Choices::default();
    choices.put("high", Some(Given::Number(yard)), &[]);
    changes.put_choices(choices);
    if let Some(lamp) = lamp {
        let mut tried = PieceTried::default();
        tried.settings.put("high", Some(Given::Number(lamp)), &[]);
        changes.put_placed("yard/lamp_2", tried);
    }
    changes
}

/// No variant keeps what is tried on one piece: `keep` leaves it and says so, `reset` gives it up.
#[test]
fn what_is_tried_on_single_pieces_stays_after_keep_and_goes_with_reset() {
    let project = Project::new();
    project.with_yard();
    project.tries("yard.kasset", &higher(5.0, Some(4.0)));

    let said = words(&project.said(&["keep", "yard.kasset", "Tall"]));
    assert_eq!(said[2..], ["still tried: yard/lamp_2: high = 4"]);
    let variants = Variants::of(&project.opened()).unwrap();
    let tall = &variants.list().unwrap().variants[0];
    let tall = variants.open(&tall.file).unwrap();
    assert_eq!(tall.changes, higher(5.0, None));
    let left = project.tried("yard.kasset");
    assert!(left.choices().is_empty());
    assert_eq!(left.placed().len(), 1);

    // With only pieces tried, nothing is kept.
    let why = project.refused(&["keep", "yard.kasset", "Low"], 2);
    assert!(why.contains("only single pieces are tried on it"), "{why}");
    assert!(why.contains("`ka place`"), "{why}");

    let said = project.said(&["reset", "yard.kasset"]);
    assert_eq!(said, "given up: yard/lamp_2: high = 4\n");
    assert!(project.tried("yard.kasset").is_empty());

    // In JSON too.
    project.tries("yard.kasset", &higher(5.0, Some(4.0)));
    let told = project.told(&["keep", "yard.kasset", "Taller"]);
    assert_eq!(told["still_tried"], json!(["yard/lamp_2: high = 4"]));
    assert_eq!(
        (&told["copied"], &told["left_out"]),
        (&json!([]), &json!([]))
    );
}

/// Files the person did not name appear in the project: they are said.
#[test]
fn keep_says_the_textures_it_copied_in_the_project() {
    let project = Project::new();
    let elsewhere = TempDir::new().unwrap();
    let wood = elsewhere.path().join("wood.png");
    fs::write(&wood, b"only copied").unwrap();
    let worn = Worn::chosen(&project.opened(), &wood).unwrap();
    let mut changes = Changes::default();
    let settings = Settings {
        texture: Some(Said::To(worn)),
        ..Settings::default()
    };
    changes.put(Target::Model, settings);

    project.tries("table.gltf", &changes);
    let told = project.told(&["keep", "table.gltf", "Wood"]);
    assert_eq!(told["action"], "written");
    let copied = told["copied"].as_array().unwrap();
    assert_eq!(copied.len(), 1);
    let folder = copied[0].as_str().unwrap();
    assert!(folder.starts_with("kassets/textures/"), "{folder}");
    assert!(project.path(folder).is_dir(), "{folder}");

    // Another picture, as the same one may not be copied again.
    let stone = elsewhere.path().join("stone.png");
    fs::write(&stone, b"copied too").unwrap();
    let worn = Worn::chosen(&project.opened(), &stone).unwrap();
    let settings = Settings {
        texture: Some(Said::To(worn)),
        ..Settings::default()
    };
    changes.put(Target::Model, settings);
    project.tries("seats/chair.gltf", &changes);
    let said = project.said(&["keep", "seats/chair.gltf", "Stone"]);
    let copied = said
        .lines()
        .filter(|it| it.starts_with("copied: kassets/textures/"));
    let copied: Vec<&str> = copied.collect();
    assert_eq!(copied.len(), 1, "{said}");
    assert!(copied[0].ends_with('/'), "{said}");
}

/// What the trial held and was not understood is not kept in the variant: it is said.
#[test]
fn keep_says_what_the_trial_held_and_left_out() {
    let project = Project::new();
    let mut changes = tinted([1, 2, 3]);
    let hidden = Settings {
        hidden: true,
        ..Settings::default()
    };
    changes.put(Target::Object("thing".to_owned()), hidden);
    project.tries("table.gltf", &changes);
    let files = project.trial_files();
    let [file] = &files[..] else {
        panic!("one trial")
    };
    let text = fs::read_to_string(file).unwrap();
    assert!(text.contains("#010203"), "{text}");
    fs::write(file, text.replace("#010203", "#01020z")).unwrap();

    let told = project.told(&["keep", "table.gltf", "Thing"]);
    assert_eq!(told["action"], "written");
    let left_out = told["left_out"].as_array().unwrap();
    assert_eq!(left_out.len(), 1, "{left_out:?}");
    assert!(
        left_out[0].as_str().unwrap().contains("tint"),
        "{left_out:?}"
    );
}

/// A trial that is not understood is set aside on opening, as the window does: `--check` does not say that
/// nothing is tried.
#[test]
fn check_says_that_a_damaged_trial_cannot_be_read() {
    let project = Project::new();
    project.tries("table.gltf", &tinted([1, 2, 3]));
    let files = project.trial_files();
    let [file] = &files[..] else {
        panic!("one trial")
    };
    fs::write(file, "not [ a trial").unwrap();

    let output = project.run(&["reset", "table.gltf", "--check"]);
    let why = text(&output.stderr);
    assert_eq!(output.status.code(), Some(3), "{why}");
    assert_eq!(output.stdout, b"");
    assert!(why.contains("It is set aside"), "{why}");
    assert!(!why.contains("nothing is tried"), "{why}");
}

/// Naming the variant that it is tried on: `--variant` alone is the way, before `--replace`.
#[test]
fn keep_by_the_name_of_its_own_variant_says_to_give_variant_alone() {
    let project = Project::new();
    let red = project.keep("table.gltf", "Red");
    let on_red = project.trials().open_on(&project.opened(), &red).unwrap();
    on_red.file.give(tinted([7, 8, 9]));
    on_red.file.write().unwrap();
    let why = project.refused(&["keep", "table.gltf", "Red", "--variant", "Red"], 2);
    assert!(why.contains("give `--variant` alone"), "{why}");
}

/// `As new`: with a name, what is tried on a variant goes in a new one, and that variant stays as it is.
#[test]
fn what_is_tried_on_a_variant_is_kept_in_a_new_one_with_a_name() {
    let project = Project::new();
    let red = project.keep("table.gltf", "Red");
    let on_red = project.trials().open_on(&project.opened(), &red).unwrap();
    on_red.file.give(tinted([7, 8, 9]));
    on_red.file.write().unwrap();

    project.said(&["keep", "table.gltf", "Tall", "--variant", "Red"]);
    let variants = Variants::of(&project.opened()).unwrap();
    let listed = variants.list().unwrap().variants;
    let tall = listed.iter().find(|it| it.name == "Tall").unwrap();
    assert_eq!(
        variants.open(&tall.file).unwrap().changes,
        tinted([7, 8, 9])
    );
    assert_eq!(variants.open(&red.file).unwrap().changes, tinted([1, 2, 3]));
    assert!(
        project
            .trials()
            .list(&project.opened())
            .unwrap()
            .models
            .is_empty()
    );
}

/// The variant is written first: when the trial cannot be written after it, the variant is taken back.
#[test]
fn a_trial_that_cannot_be_written_takes_the_variant_back() {
    let project = Project::new();
    let red = project.keep("table.gltf", "Red");
    let on_red = project.trials().open_on(&project.opened(), &red).unwrap();
    on_red.file.give(tinted([7, 8, 9]));
    on_red.file.write().unwrap();
    project.tries("table.gltf", &tinted([4, 5, 6]));
    let folder = project.trials_folder();
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o500)).unwrap();

    // A new one is removed, one written over is as it was, to the byte.
    project.refused(&["keep", "table.gltf", "Tall"], 3);
    project.refused(&["keep", "table.gltf", "--variant", "Red"], 3);
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(project.tried("table.gltf"), tinted([4, 5, 6]));
    let on_red = project.trials().open_on(&project.opened(), &red).unwrap();
    assert_eq!(on_red.changes, tinted([7, 8, 9]));
}

/// What is tried on a model that is not there any more goes to another one with `give`.
#[test]
fn keep_on_a_model_that_is_gone_points_at_give() {
    let project = Project::new();
    project.tries("stool.gltf", &tinted([1, 2, 3]));
    let why = project.refused(&["keep", "stool.gltf", "Red"], 2);
    assert!(why.contains("ka variants give"), "{why}");
    assert_eq!(project.tried("stool.gltf"), tinted([1, 2, 3]));
}

/// An agent that reads only JSON is told why nothing was kept.
#[test]
fn keep_refused_says_why_in_json() {
    let project = Project::new();
    let output = project.run(&["keep", "table.gltf", "Red", "--json"]);
    assert_eq!(output.status.code(), Some(2));
    let told = document(&output);
    assert_eq!(told["error"]["kind"], "usage");
    let why = told["error"]["message"].as_str().unwrap();
    assert!(why.contains("nothing is tried on it"), "{why}");
    assert!(project.files().is_empty());
}

const BENCH: &str = "\
return ka.model({
	version = 1,
	settings = { ka.length('width', 1.2, { min = 0.6, max = 2 }), ka.switch('back', true) },
	make = function(s)
		local things = { ka.part('seat', { ka.box(s.width, 0.05, 0.4):move(0, 0.45, 0) }) }
		if s.back then
			table.insert(things, ka.part('back', { ka.box(s.width, 0.4, 0.05):move(0, 0.7, -0.2) }))
		end
		return ka.part('bench', things)
	end,
})
";

impl Project {
    fn with_bench(&self) {
        fs::write(self.path("bench.kasset"), BENCH).unwrap();
    }

    fn variant(&self, name: &str) -> Variant {
        let variants = Variants::of(&self.opened()).unwrap();
        let listed = variants.list().unwrap().variants;
        let found = listed.iter().find(|it| it.name == name).unwrap();
        variants.open(&found.file).unwrap()
    }

    /// What the file of that variant holds.
    fn text_of(&self, name: &str) -> String {
        let file = self.variant(name).file;
        fs::read_to_string(self.path(&format!("kassets/variants/{file}.toml"))).unwrap()
    }

    fn inspected(&self, args: &[&str]) -> Output {
        let binary = Path::new(env!("CARGO_BIN_EXE_kassets"));
        let mut command = command(binary, &self.path(""), &self.home);
        command.arg("inspect").args(args).output().unwrap()
    }
}

/// The settings of the bench, each given in the window as one gesture.
fn chosen(all: &[(&str, Given)]) -> Changes {
    let mut trial = Trial::new(Changes::default());
    for (name, value) in all {
        trial.choose(name, Some(value.clone()), &["width", "back"]);
    }
    trial.changes().clone()
}

fn narrow() -> Changes {
    chosen(&[
        ("width", Given::Number(0.62)),
        ("back", Given::Switch(false)),
    ])
}

#[test]
fn keep_writes_the_settings_that_are_given() {
    let project = Project::new();
    project.with_bench();
    let args = [
        "keep",
        "bench.kasset",
        "Narrow",
        "--set",
        "width=0.62",
        "--set",
        "back=false",
    ];
    let said = words(&project.said(&args));
    let kept = project.variant("Narrow");
    let file = format!("{}.toml", kept.file);
    assert_eq!(
        said,
        [
            format!("bench.kasset Narrow {file}"),
            format!("written: kassets/variants/{file}"),
        ]
    );
    // To the byte what `Keep` writes in the window for the same settings.
    let window = Project::new();
    window.with_bench();
    let variants = Variants::of(&window.opened()).unwrap();
    variants
        .keep(&window.path("bench.kasset"), "Narrow", &narrow())
        .unwrap();
    assert_eq!(project.text_of("Narrow"), window.text_of("Narrow"));
    assert!(project.tried("bench.kasset").is_empty());
}

#[test]
fn keep_with_set_writes_only_what_differs_from_the_script() {
    let project = Project::new();
    project.with_bench();
    let args = ["keep", "bench.kasset", "Plain"];
    project.said(&[&args[..], &["--set", "width=1.2", "--set", "back=false"]].concat());
    let only_back = chosen(&[("back", Given::Switch(false))]);
    assert_eq!(project.variant("Plain").changes, only_back);
    assert_eq!(project.variant("Plain").changes.choices().len(), 1);

    // What the script says already keeps nothing.
    let why = project.refused(&[&args[..], &["--set", "back=true"]].concat(), 2);
    assert!(why.contains("nothing differs from it"), "{why}");
}

#[test]
fn keep_with_set_comes_over_what_is_tried() {
    let project = Project::new();
    project.with_bench();
    let mut tried = chosen(&[
        ("width", Given::Number(0.8)),
        ("back", Given::Switch(false)),
    ]);
    tried.put(Target::Model, tinted([1, 2, 3]).get(&Target::Model));
    project.tries("bench.kasset", &tried);

    let args = ["keep", "bench.kasset", "Narrow", "--set", "width=0.62"];
    project.said(&args);
    let mut wanted = narrow();
    wanted.put(Target::Model, tinted([1, 2, 3]).get(&Target::Model));
    assert_eq!(project.variant("Narrow").changes, wanted);
    assert!(project.tried("bench.kasset").is_empty());

    // The value of the script, typed over one that is tried, gives it back to the script.
    project.tries("bench.kasset", &tried);
    project.said(&["keep", "bench.kasset", "Wide", "--set", "width=1.2"]);
    let mut wanted = chosen(&[("back", Given::Switch(false))]);
    wanted.put(Target::Model, tinted([1, 2, 3]).get(&Target::Model));
    assert_eq!(project.variant("Wide").changes, wanted);
}

#[test]
fn keep_with_set_over_a_variant() {
    let project = Project::new();
    project.with_bench();
    let wide = chosen(&[("width", Given::Number(1.8))]);
    let variants = Variants::of(&project.opened()).unwrap();
    let kept = variants
        .keep(&project.path("bench.kasset"), "Wide", &wide)
        .unwrap();

    let args = ["keep", "bench.kasset", "--variant", "Wide"];
    project.said(&[&args[..], &["--set", "back=false"]].concat());
    let both = chosen(&[
        ("width", Given::Number(1.8)),
        ("back", Given::Switch(false)),
    ]);
    let over = project.variant("Wide");
    assert_eq!((&over.file, &over.changes), (&kept.file, &both));
    assert_eq!(project.files().len(), 1);
    let on_wide = project.trials().open_on(&project.opened(), &over).unwrap();
    assert_eq!(on_wide.changes, both);

    // With a name, in a new one, and the variant stays as it is.
    project.said(&[&args[..], &["Low", "--set", "width=0.7"]].concat());
    let low = chosen(&[
        ("width", Given::Number(0.7)),
        ("back", Given::Switch(false)),
    ]);
    assert_eq!(project.variant("Low").changes, low);
    assert_eq!(project.variant("Wide").changes, both);
}

#[test]
fn keep_with_a_setting_the_script_does_not_take_is_a_wrong_command() {
    let project = Project::new();
    project.with_bench();
    let tried = chosen(&[("width", Given::Number(0.8))]);
    project.tries("bench.kasset", &tried);
    // The words of `--set` of the other commands, to the letter.
    let cases: [(&str, &[&str]); 5] = [
        ("bench.kasset", &["--set", "widht=1"]),
        ("bench.kasset", &["--set", "width=3"]),
        ("bench.kasset", &["--set", "width=1", "--set", "width=1.1"]),
        ("bench.kasset", &["--set", "detail=light"]),
        ("table.gltf", &["--set", "width=1"]),
    ];
    for (model, set) in cases {
        let why = project.refused(&[&["keep", model, "Other"][..], set].concat(), 2);
        let inspected = project.inspected(&[&[model][..], set].concat());
        assert_eq!(inspected.status.code(), Some(2), "{set:?}");
        assert_eq!(why, text(&inspected.stderr), "{set:?}");
    }
    let why = project.refused(&["keep", "bench.kasset", "Other", "--set", "width"], 2);
    assert!(why.contains("a setting is NAME=VALUE"), "{why}");
    let one = [
        "keep",
        "bench.kasset",
        "Other",
        "--set",
        "bench/seat:width=1",
    ];
    let why = project.refused(&one, 2);
    assert!(why.contains("ka place"), "{why}");
    assert!(why.contains("--setting"), "{why}");
    // What was tried waits, as it was.
    assert_eq!(project.tried("bench.kasset"), tried);
}

const SEAT: &str =
    r##"{ object = "thing", steps = [{ region = [0, 0.45, 0.1] }], tint = "#3f6a8c" }"##;

#[test]
fn keep_with_a_zone_writes_it_on_its_object() {
    let project = Project::new();
    let zone = format!("zone.Seat={SEAT}");
    project.said(&["keep", "table.gltf", "Seat", "--set", &zone]);
    let mut wanted = Changes::default();
    wanted.take_zones(&read_zone("Seat", SEAT).unwrap());
    let kept = project.variant("Seat").changes;
    assert_eq!(kept, wanted);
    let on: Vec<&Target> = kept.zones().map(|(on, _)| on).collect();
    let seat = Target::Zone {
        object: "thing".to_owned(),
        zone: "Seat".to_owned(),
    };
    assert_eq!(on, [&seat]);

    // With what is tried on it, over it; a zone that is not understood is said as `render` says it.
    project.tries("table.gltf", &tinted([1, 2, 3]));
    let bad = "zone.Seat={ object = ";
    let why = project.refused(&["keep", "table.gltf", "Other", "--set", bad], 2);
    let inspected = project.inspected(&["table.gltf", "--set", bad]);
    assert_eq!(why, text(&inspected.stderr));
    project.said(&["keep", "table.gltf", "Tinted", "--set", &zone]);
    wanted.put(Target::Model, tinted([1, 2, 3]).get(&Target::Model));
    assert_eq!(project.variant("Tinted").changes, wanted);
}

/// The window opens the model wearing it, with nothing that is not kept, and the settings that were given.
#[test]
fn keep_with_set_is_read_by_the_window_as_kept() {
    let project = Project::new();
    project.with_bench();
    let args = ["keep", "bench.kasset", "Narrow", "--set", "width=0.62"];
    project.said(&[&args[..], &["--set", "back=false"]].concat());
    let narrow = project.variant("Narrow");
    assert!(narrow.wrong.is_empty());
    assert!(project.tried("bench.kasset").is_empty());
    let on_it = project
        .trials()
        .open_on(&project.opened(), &narrow)
        .unwrap();
    assert!(!on_it.has_moved);
    assert_eq!(on_it.changes, narrow.changes);

    let output = project.inspected(&["bench.kasset", "--variant", "Narrow", "--json"]);
    assert_eq!(output.stderr, b"", "{}", text(&output.stderr));
    let found = document(&output);
    let value = |name: &str| {
        let all = found["settings"].as_array().unwrap();
        let setting = all.iter().find(|it| it["name"] == name).unwrap();
        setting["value"].clone()
    };
    assert_eq!((value("width"), value("back")), (json!(0.62), json!(false)));
    let parts = found["parts"].to_string();
    assert!(!parts.contains("bench/back"), "{parts}");
}

/// An agent writes a trial without `base`: it is one on the variant as it is, and is kept over it.
#[test]
fn a_trial_without_a_base_is_on_the_variant_as_it_is() {
    let project = Project::new();
    let red = project.keep("table.gltf", "Red");
    let on_red = project.trials().open_on(&project.opened(), &red).unwrap();
    on_red.file.give(tinted([7, 8, 9]));
    on_red.file.write().unwrap();
    let files = project.trial_files();
    let [file] = &files[..] else {
        panic!("one trial");
    };
    let text = fs::read_to_string(file).unwrap();
    let without: Vec<&str> = text.lines().filter(|it| !it.starts_with("base")).collect();
    assert_ne!(without.len(), text.lines().count(), "{text}");
    fs::write(file, without.join("\n")).unwrap();

    project.said(&["keep", "table.gltf", "--variant", "Red"]);
    let variants = Variants::of(&project.opened()).unwrap();
    assert_eq!(variants.open(&red.file).unwrap().changes, tinted([7, 8, 9]));
    assert!(project.trial_files().is_empty());
}

/// A name is found as it is compared when a variant is made: without its accents and capitals.
#[test]
fn a_variant_is_found_by_its_name_without_accents() {
    let project = Project::new();
    project.keep("table.gltf", "Tall");
    project.keep("table.gltf", "ÉTÉ 2");
    let summer = project.keep("table.gltf", "Été");
    let on_summer = project
        .trials()
        .open_on(&project.opened(), &summer)
        .unwrap();
    on_summer.file.give(tinted([7, 8, 9]));
    on_summer.file.write().unwrap();

    let told = project.told(&["reset", "table.gltf", "--variant", "ete", "--check"]);
    assert_eq!(told["action"], "checked");
    assert_eq!(told["variant"], format!("{}.toml", summer.file));
    let why = project.refused(&["reset", "table.gltf", "--variant", "ete 3"], 2);
    assert!(why.contains("no variant `ete 3`"), "{why}");
}

/// A setting that the script does not have any more is kept, and said at once: it changes nothing.
#[test]
fn keep_says_the_settings_that_are_gone() {
    let project = Project::new();
    project.with_yard();
    let mut choices = Choices::default();
    choices.put("high", Some(Given::Number(4.0)), &[]);
    choices.put("arm", Some(Given::Switch(true)), &[]);
    let mut changes = Changes::default();
    changes.put_choices(choices);
    project.tries("lamp.kasset", &changes);

    let said = words(&project.said(&["keep", "lamp.kasset", "Tall"]));
    assert_eq!(said[2..], ["not a setting of the script: arm = true"]);
}

/// `--replace` says what the variant said before, as `reset` says what it gives up.
#[test]
fn a_variant_that_is_replaced_is_said_as_it_was() {
    let project = Project::new();
    project.keep("table.gltf", "Red");
    project.tries("table.gltf", &tinted([4, 5, 6]));
    let said = words(&project.said(&["keep", "table.gltf", "red", "--replace"]));
    assert_eq!(said[2..], ["it said: the model: tint #010203"]);

    project.tries("table.gltf", &tinted([7, 8, 9]));
    let told = project.told(&["keep", "table.gltf", "red", "--replace"]);
    assert_eq!(told["replaced"], json!(["the model: tint #040506"]));
    project.tries("table.gltf", &tinted([1, 2, 3]));
    let told = project.told(&["keep", "table.gltf", "Blue"]);
    assert_eq!(told["replaced"], json!([]));
}

/// A disk that refuses the variant is said with the folder it refuses.
#[test]
fn a_folder_that_cannot_be_written_is_named() {
    let project = Project::new();
    project.tries("table.gltf", &tinted([1, 2, 3]));
    let folder = project.path("kassets/variants");
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o500)).unwrap();
    let why = project.refused(&["keep", "table.gltf", "Red"], 3);
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(why.contains("kassets/variants: the disk refuses"), "{why}");
    assert_eq!(project.tried("table.gltf"), tinted([1, 2, 3]));
}

/// The file of a variant goes, by Git for instance: what was tried on it becomes what is tried on the model, and
/// it is said, with how it ends. Once the model has its own, both are said.
#[test]
fn what_was_tried_on_a_variant_that_went_away_is_said() {
    let project = Project::new();
    let tall = project.keep("table.gltf", "Tall");
    let on_tall = project.trials().open_on(&project.opened(), &tall).unwrap();
    on_tall.file.give(tinted([7, 8, 9]));
    on_tall.file.write().unwrap();
    let file = project.path(&format!("kassets/variants/{}.toml", tall.file));
    fs::remove_file(file).unwrap();

    let output = project.run(&["reset", "table.gltf", "--check"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        text(&output.stdout),
        "to give up: the model: tint #070809\n"
    );
    let warned = text(&output.stderr);
    assert!(
        warned.contains(&format!("its variant {}.toml", tall.file)),
        "{warned}"
    );
    assert!(warned.contains("ka variants reset table.gltf"), "{warned}");
    let binary = Path::new(env!("CARGO_BIN_EXE_kassets"));
    let mut inspect = command(binary, &project.path(""), &project.home);
    let output = inspect
        .args(["inspect", "table.gltf", "--trial"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let warned = text(&output.stderr);
    assert!(warned.contains("which is not there any more"), "{warned}");

    // The model has its own: it is the one that is ended first, and the other is said with what it holds.
    project.tries("table.gltf", &tinted([1, 2, 3]));
    let output = project.run(&["reset", "table.gltf"]);
    assert_eq!(text(&output.stdout), "given up: the model: tint #010203\n");
    let warned = text(&output.stderr);
    assert!(warned.contains("tint #070809"), "{warned}");
    let output = project.run(&["reset", "table.gltf"]);
    assert_eq!(text(&output.stdout), "given up: the model: tint #070809\n");
    assert!(project.trial_files().is_empty());
}
