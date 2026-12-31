//! `ka variants give`: what is tried on a model goes to its new name, but for what the model does not take.

#[allow(dead_code)]
mod common;

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

use kassets_core::changes::{
    Changes, Choices, Given, PieceTried, Said, Settings, Target, Tint, TriedVariant,
};
use kassets_core::trials::Trials;
use kassets_core::variants::Variants;
use kassets_core::{Folder, state};
use serde_json::{Value, json};
use tempfile::TempDir;

use common::{command, document, text};

const LAMP: &str = "\
local red = ka.material('red', { tint = '#cc0000', roughness = 1 })
return ka.model({
	version = 1,
	settings = { ka.length('high', 3, { min = 2, max = 6 }), ka.switch('arm', true) },
	make = function(s)
		local things = { ka.box(0.4, s.high, 0.4):move(0, s.high / 2, 0):paint(red) }
		if s.arm then
			table.insert(things, ka.part('arm', { ka.box(1, 0.2, 0.2):paint(red) }):move(0, s.high, 0))
		end
		return ka.part('lamp', things)
	end,
})
";

const YARD: &str = "\
local lamp = require('./lamp.kasset')
return ka.model({
	version = 1,
	make = function()
		return ka.part('yard', {
			ka.part('ground', { ka.box(8, 0.1, 2) }),
			lamp:make({}):named('lamp_1'),
		})
	end,
})
";

/// The names of before.
const OLD_LAMP: &str = "lamp.luau";
const OLD_YARD: &str = "yard.luau";

/// A project whose models have their new names, and a home where the trials are.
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
        fs::write(project.path("lamp.kasset"), LAMP).unwrap();
        fs::write(project.path("yard.kasset"), YARD).unwrap();
        project
    }

    fn path(&self, name: &str) -> PathBuf {
        fs::canonicalize(self.folder.path()).unwrap().join(name)
    }

    fn opened(&self) -> Folder {
        Folder::open(&self.path("")).unwrap()
    }

    fn trials(&self) -> Trials {
        let state = state::path(Some(self.home.path().as_os_str()), None);
        Trials::beside(&state.unwrap())
    }

    /// Tries this on a model, there or not.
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

    fn give<S: AsRef<OsStr>>(&self, args: &[S]) -> Output {
        let binary = Path::new(env!("CARGO_BIN_EXE_kassets"));
        let mut command = command(binary, &self.path(""), &self.home);
        let output = command.args(["variants", "give"]).args(args).output();
        output.expect("kassets starts")
    }

    /// The lines of what the command says, once it did what was asked.
    #[track_caller]
    fn said(&self, args: &[&str]) -> Vec<String> {
        let output = self.give(args);
        assert_eq!(output.stderr, b"", "{}", text(&output.stderr));
        assert_eq!(output.status.code(), Some(0));
        text(&output.stdout).lines().map(str::to_owned).collect()
    }

    /// Why the command is refused, with this code. No trial is written.
    #[track_caller]
    fn refused<S: AsRef<OsStr>>(&self, args: &[S], code: i32) -> String {
        let before = self.files();
        let output = self.give(args);
        let why = text(&output.stderr);
        assert_eq!(output.status.code(), Some(code), "{why}");
        assert_eq!(output.stdout, b"");
        assert_eq!(self.files(), before);
        why
    }

    /// The files of the trials, and what they hold.
    fn files(&self) -> BTreeMap<PathBuf, String> {
        let state = state::path(Some(self.home.path().as_os_str()), None).unwrap();
        let Ok(entries) = fs::read_dir(state.with_file_name("trials")) else {
            return BTreeMap::new();
        };
        let paths = entries.map(|entry| entry.unwrap().path());
        let paths = paths.filter(|path| path.extension().is_some_and(|it| it == "toml"));
        paths
            .map(|path| (path.clone(), fs::read_to_string(path).unwrap()))
            .collect()
    }
}

fn choices(all: &[(&str, Given)]) -> Choices {
    let mut choices = Choices::default();
    for (name, value) in all {
        choices.put(name, Some(value.clone()), &[]);
    }
    choices
}

fn settings(all: &[(&str, Given)]) -> Changes {
    let mut changes = Changes::default();
    changes.put_choices(choices(all));
    changes
}

fn tinted(mut changes: Changes, target: Target) -> Changes {
    let settings = Settings {
        tint: Some(Said::To(Tint([1, 2, 3]))),
        ..Settings::default()
    };
    changes.put(target, settings);
    changes
}

fn red() -> Target {
    Target::Material("red".to_owned())
}

fn object(path: &str) -> Target {
    Target::Object(path.to_owned())
}

#[test]
fn what_is_tried_on_a_model_follows_it_to_its_new_name() {
    let project = Project::new();
    let changes = tinted(settings(&[("high", Given::Number(4.0))]), red());
    project.tries(OLD_LAMP, &changes);
    let (_, before) = project.files().pop_first().unwrap();

    let said = project.said(&[OLD_LAMP, "lamp.kasset"]);
    let expected = [
        "lamp.kasset: 1 trial",
        "given: high = 4",
        "given: material `red`: tint #010203",
    ];
    assert_eq!(said, expected);
    assert_eq!(project.tried("lamp.kasset"), changes);
    // The old one is no more, and nothing else than the path of the model is another.
    let files = project.files();
    assert_eq!(files.len(), 1);
    let now = files.values().next().unwrap();
    assert_eq!(*now, before.replace("lamp.luau", "lamp.kasset"));

    let why = project.refused(&[OLD_LAMP, "lamp.kasset"], 2);
    assert!(why.contains("nothing is tried on it"), "{why}");
}

#[test]
fn what_the_model_does_not_take_is_said_and_stays() {
    let project = Project::new();
    let left = [
        ("high", Given::Number(9.0)),
        ("arm", Given::Number(1.0)),
        ("wide", Given::Number(2.0)),
    ];
    let left = tinted(settings(&left), object("lamp/shade"));
    project.tries(OLD_LAMP, &tinted(left.clone(), red()));

    let told = document(&project.give(&[OLD_LAMP, "lamp.kasset", "--json"]));
    assert_eq!(
        (&told["action"], &told["trials"]),
        (&json!("written"), &json!(1))
    );
    let all: Vec<&Value> = told["tried"].as_array().unwrap().iter().collect();
    let expected = [
        ("material `red`: tint #010203", None),
        (
            "high = 9",
            Some("the setting \"high\" is 9: from 2 to 6 metres"),
        ),
        ("arm = 1", Some("the setting \"arm\" is 1: true or false")),
        ("wide = 2", Some("there is no setting \"wide\"")),
        (
            "object `lamp/shade`: tint #010203",
            Some("the model does not have it"),
        ),
    ];
    assert_eq!(all.len(), expected.len(), "{all:?}");
    for (it, (what, why)) in all.into_iter().zip(expected) {
        assert_eq!((&it["what"], &it["variant"]), (&json!(what), &Value::Null));
        let stays = it["stays"].as_str();
        assert_eq!(stays.is_some(), why.is_some(), "{it}");
        assert!(
            stays
                .unwrap_or_default()
                .starts_with(why.unwrap_or_default()),
            "{it}"
        );
    }
    assert_eq!(
        project.tried("lamp.kasset"),
        tinted(Changes::default(), red())
    );
    // The old one keeps those alone.
    assert_eq!(project.tried(OLD_LAMP), left);

    // Nothing of what is left goes: it is said again, and nothing is written.
    let before = project.files();
    let said = project.said(&[OLD_LAMP, "lamp.kasset"]);
    assert_eq!(said[0], "lamp.kasset: nothing goes to it");
    assert!(said[1..].iter().all(|line| line.starts_with("stays: ")));
    assert_eq!(project.files(), before);
}

#[test]
fn a_part_that_another_setting_brings_back_goes() {
    let project = Project::new();
    let changes = settings(&[("arm", Given::Switch(false))]);
    let changes = tinted(changes, object("lamp/arm"));
    project.tries(OLD_LAMP, &changes);
    project.said(&[OLD_LAMP, "lamp.kasset"]);
    assert_eq!(project.tried("lamp.kasset"), changes);
}

#[test]
fn what_is_tried_on_the_pieces_of_an_assembly_goes_piece_by_piece() {
    let project = Project::new();
    let worn = TriedVariant::Named("worn-2k4p".to_owned());
    let tried = |names: &[&str], variant: &TriedVariant| {
        let all: Vec<_> = names.iter().map(|it| (*it, Given::Number(4.0))).collect();
        let mut tried = PieceTried::from(choices(&all));
        tried.variant = variant.clone();
        tried
    };
    let none = TriedVariant::AsPlaced;
    let mut changes = Changes::default();
    changes.put_placed("yard/lamp_1", tried(&["high", "wide"], &worn));
    changes.put_placed("yard/ground", tried(&["high"], &none));
    changes.put_placed("yard/lamp_9", tried(&["high"], &none));
    project.tries(OLD_YARD, &changes);

    let said = project.said(&[OLD_YARD, "yard.kasset"]);
    assert_eq!(
        said[..2],
        ["yard.kasset: 1 trial", "given: yard/lamp_1: high = 4"]
    );
    let stays = |what: &str| {
        let start = format!("stays: {what}: ");
        said.iter().any(|line| line.starts_with(&start))
    };
    for what in [
        "yard/lamp_1: wide = 4",
        "yard/lamp_1: variant worn-2k4p",
        "yard/ground: high = 4",
        "yard/lamp_9: high = 4",
    ] {
        assert!(stays(what), "{what}: {said:?}");
    }
    let mut goes = Changes::default();
    goes.put_placed("yard/lamp_1", tried(&["high"], &none));
    assert_eq!(project.tried("yard.kasset"), goes);
    changes.put_placed("yard/lamp_1", tried(&["wide"], &worn));
    assert_eq!(project.tried(OLD_YARD), changes);
}

#[test]
fn a_trial_that_is_there_already_is_not_written_over() {
    let project = Project::new();
    project.tries(OLD_LAMP, &settings(&[("high", Given::Number(4.0))]));
    project.tries("lamp.kasset", &settings(&[("high", Given::Number(5.0))]));
    let why = project.refused(&[OLD_LAMP, "lamp.kasset"], 2);
    assert!(why.contains("something is tried on it already"), "{why}");
    assert!(why.contains("`Keep`"), "{why}");
}

/// The files of the variants name the new model already, as once the page about moving a project is followed.
#[test]
fn what_is_tried_on_a_variant_follows_it() {
    let project = Project::new();
    let old = project.path("old.kasset");
    fs::rename(project.path("lamp.kasset"), &old).unwrap();
    let variants = Variants::of(&project.opened()).unwrap();
    let blue = variants.keep(&old, "Blue", &tinted(Changes::default(), red()));
    let blue = blue.unwrap();
    let trial = project.trials().open_on(&project.opened(), &blue).unwrap();
    let changes = tinted(settings(&[("high", Given::Number(4.0))]), red());
    trial.file.give(changes.clone());
    trial.file.write().unwrap();
    fs::rename(&old, project.path("lamp.kasset")).unwrap();
    let file = project
        .path("kassets/variants")
        .join(format!("{}.toml", blue.file));
    let kept = fs::read_to_string(&file).unwrap();
    fs::write(&file, kept.replace("old.kasset", "lamp.kasset")).unwrap();

    let said = project.said(&["old.kasset", "lamp.kasset"]);
    let line = format!("given: {}.toml: high = 4", blue.file);
    assert!(said.contains(&line), "{said:?}");
    let blue = variants.open(&blue.file).unwrap();
    let opened = project.trials().open_on(&project.opened(), &blue).unwrap();
    assert_eq!(opened.changes, changes);
    assert!(!opened.has_moved);
}

#[test]
fn what_cannot_be_given_is_refused() {
    let project = Project::new();
    let changes = settings(&[("high", Given::Number(4.0))]);
    project.tries(OLD_LAMP, &changes);
    let why = project.refused(&["none.luau", "lamp.kasset"], 2);
    assert!(why.contains("nothing is tried on it"), "{why}");
    let why = project.refused(&[OLD_LAMP], 2);
    assert!(why.contains("give the model that takes"), "{why}");
    project.refused(&[OLD_LAMP, "none.kasset"], 3);

    // The model is there: it finds what is tried on it.
    project.tries("yard.kasset", &changes);
    let why = project.refused(&["yard.kasset", "lamp.kasset"], 2);
    assert!(why.contains("it is there"), "{why}");

    // One that does not run says nothing of what goes with it.
    fs::write(project.path("broken.kasset"), "return ka.model(").unwrap();
    let why = project.refused(&[OLD_LAMP, "broken.kasset"], 1);
    assert!(why.contains("broken.kasset"), "{why}");
}

#[cfg(target_os = "linux")]
#[test]
fn a_path_that_leads_out_or_that_is_no_text_is_refused() {
    use std::os::unix::ffi::OsStrExt;

    let project = Project::new();
    project.tries(OLD_LAMP, &settings(&[("high", Given::Number(4.0))]));
    let away = TempDir::new().unwrap();
    let outside = away.path().join("lamp.kasset");
    // It is not even run.
    fs::write(&outside, "error('it ran')").unwrap();
    std::os::unix::fs::symlink(&outside, project.path("link.kasset")).unwrap();
    for to in [outside.to_str().unwrap(), "link.kasset"] {
        let why = project.refused(&[OLD_LAMP, to], 2);
        assert!(why.contains("not in the project"), "{why}");
    }
    let odd = OsStr::from_bytes(b"lamp-\xff.luau");
    project.refused(&[odd, OsStr::new("lamp.kasset")], 3);
    let odd = OsStr::from_bytes(b"lamp-\xff.kasset");
    fs::write(project.path("").join(odd), LAMP).unwrap();
    project.refused(&[OsStr::new(OLD_LAMP), odd], 3);
}
