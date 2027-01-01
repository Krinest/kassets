//! `ka variants give`: what is tried on a model goes to its new name, whole: what the model does not
//! take waits in it, and is said.

#[allow(dead_code)]
mod common;

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

use kassets_core::changes::{
    Changes, Choices, Given, PieceTried, Said, Settings, Target, TextureFile, Tint, TriedVariant,
    Worn,
};
use kassets_core::trials::Trials;
use kassets_core::variants::{Variant, Variants};
use kassets_core::{Folder, Role, state};
use serde_json::json;
use tempfile::TempDir;

use common::{command, document, gltf, text};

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
/// That of a lamp that a variant is kept of.
const OLD_NAME: &str = "old.kasset";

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

    /// The lamp when it had the name of before, with a variant, and something tried on it.
    fn blue(&self, kept: &Changes, tried: &Changes) -> Variant {
        let old = self.path(OLD_NAME);
        fs::copy(self.path("lamp.kasset"), &old).unwrap();
        let blue = Variants::of(&self.opened()).unwrap();
        let blue = blue.keep(&old, "Blue", kept).unwrap();
        let trial = self.trials().open_on(&self.opened(), &blue).unwrap();
        trial.file.give(tried.clone());
        trial.file.write().unwrap();
        fs::remove_file(&old).unwrap();
        blue
    }

    /// What is tried on a variant, which is the one that the trial began on.
    #[track_caller]
    fn tried_on(&self, variant: &Variant) -> Changes {
        let variant = Variants::of(&self.opened()).unwrap().open(&variant.file);
        let opened = self.trials().open_on(&self.opened(), &variant.unwrap());
        let opened = opened.unwrap();
        assert!(!opened.has_moved);
        opened.changes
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

    /// The same with a warning: the lines of what it says, and the warnings.
    #[track_caller]
    fn warned(&self, args: &[&str]) -> (Vec<String>, Vec<String>) {
        let output = self.give(args);
        let warned = text(&output.stderr);
        assert_eq!(output.status.code(), Some(0), "{warned}");
        let lines = |text: &str| text.lines().map(str::to_owned).collect();
        (lines(&text(&output.stdout)), lines(&warned))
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
fn what_the_model_does_not_take_waits_in_a_trial_that_goes_whole() {
    let project = Project::new();
    let changes = [
        ("high", Given::Number(9.0)),
        ("arm", Given::Number(1.0)),
        ("wide", Given::Number(2.0)),
    ];
    let changes = tinted(settings(&changes), object("lamp/shade"));
    let changes = tinted(changes, red());
    project.tries(OLD_LAMP, &changes);
    let (_, before) = project.files().pop_first().unwrap();

    let told = document(&project.give(&[OLD_LAMP, "lamp.kasset", "--json"]));
    assert_eq!(
        (&told["action"], &told["trials"], &told["has_stayed"]),
        (&json!("written"), &json!(1), &json!(false))
    );
    let all = told["tried"].as_array().unwrap();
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
            Some("it is not there with these settings"),
        ),
    ];
    assert_eq!(all.len(), expected.len(), "{all:?}");
    for (what, why) in expected {
        let it = all.iter().find(|it| it["what"] == what);
        let it = it.unwrap_or_else(|| panic!("{what}: {all:?}"));
        assert!(it["variant"].is_null(), "{it}");
        let waits = it["waits"].as_str();
        assert_eq!(waits.is_some(), why.is_some(), "{it}");
        let why = why.unwrap_or_default();
        assert!(waits.unwrap_or_default().starts_with(why), "{it}");
    }
    assert_eq!(project.tried("lamp.kasset"), changes);
    let files = project.files();
    assert_eq!(files.len(), 1);
    let now = files.values().next().unwrap();
    assert_eq!(*now, before.replace("lamp.luau", "lamp.kasset"));
}

/// Put out, its tint only sleeps: it is not said to be gone.
#[test]
fn a_part_that_another_setting_brings_back_waits() {
    let project = Project::new();
    let changes = settings(&[("arm", Given::Switch(false))]);
    let changes = tinted(changes, object("lamp/arm"));
    project.tries(OLD_LAMP, &changes);
    let said = project.said(&[OLD_LAMP, "lamp.kasset"]);
    assert_eq!(said[1], "given: arm = false");
    let waits = "waits: object `lamp/arm`: tint #010203: it is not there with these settings";
    assert!(said[2].starts_with(waits), "{said:?}");
    assert_eq!(project.tried("lamp.kasset"), changes);
}

#[test]
fn what_is_tried_on_the_pieces_of_an_assembly_is_said_one_by_one() {
    let project = Project::new();
    let tried = |names: &[&str], variant: TriedVariant| {
        let all: Vec<_> = names.iter().map(|it| (*it, Given::Number(4.0))).collect();
        let mut tried = PieceTried::from(choices(&all));
        tried.variant = variant;
        tried
    };
    let worn = TriedVariant::Named("worn-2k4p".to_owned());
    let mut changes = Changes::default();
    changes.put_placed("yard/lamp_1", tried(&["high", "wide"], worn));
    changes.put_placed("yard/ground", tried(&["high"], TriedVariant::AsPlaced));
    changes.put_placed("yard/lamp_9", tried(&["high"], TriedVariant::AsPlaced));
    project.tries(OLD_YARD, &changes);

    let said = project.said(&[OLD_YARD, "yard.kasset"]);
    assert_eq!((said.len(), &*said[0]), (6, "yard.kasset: 1 trial"));
    let given = "given: yard/lamp_1: high = 4";
    assert!(said.iter().any(|line| line == given), "{said:?}");
    for what in [
        "yard/lamp_1: wide = 4",
        "yard/lamp_1: variant worn-2k4p",
        "yard/ground: high = 4",
        "yard/lamp_9: high = 4",
    ] {
        let start = format!("waits: {what}: ");
        let is_said = said.iter().any(|line| line.starts_with(&start));
        assert!(is_said, "{what}: {said:?}");
    }
    assert_eq!(project.tried("yard.kasset"), changes);
}

#[test]
fn a_file_takes_no_setting() {
    let project = Project::new();
    let lamp = gltf(json!([{"name": "lamp", "mesh": 0}]), json!({}));
    fs::write(project.path("lamp.gltf"), lamp).unwrap();
    let changes = settings(&[("high", Given::Number(4.0))]);
    let mut changes = tinted(tinted(changes, object("lamp")), object("lamp/shade"));
    let piece = PieceTried::from(choices(&[("high", Given::Number(4.0))]));
    changes.put_placed("lamp/arm", piece);
    project.tries(OLD_LAMP, &changes);

    let said = project.said(&[OLD_LAMP, "lamp.gltf"]);
    let expected = [
        "lamp.gltf: 1 trial",
        "waits: high = 4: a file has no setting",
        "waits: lamp/arm: high = 4: a file has no part that is made with other settings",
        "given: object `lamp`: tint #010203",
        "waits: object `lamp/shade`: tint #010203: the model does not have it",
    ];
    assert_eq!(said.len(), expected.len(), "{said:?}");
    for (line, expected) in said.iter().zip(expected) {
        assert!(line.starts_with(expected), "{line}");
    }
    assert_eq!(project.tried("lamp.gltf"), changes);
}

#[test]
fn a_trial_that_is_there_already_is_not_written_over() {
    let project = Project::new();
    project.tries(OLD_LAMP, &settings(&[("high", Given::Number(4.0))]));
    project.tries("lamp.kasset", &settings(&[("high", Given::Number(5.0))]));
    let why = project.refused(&[OLD_LAMP, "lamp.kasset"], 2);
    assert!(why.contains("something is tried on it already"), "{why}");
    assert!(why.contains("ka variants keep"), "{why}");
}

/// The files of the variants name the new model already, as once the page about moving a project is followed.
#[test]
fn what_is_tried_on_a_variant_follows_it() {
    let project = Project::new();
    let changes = tinted(settings(&[("high", Given::Number(4.0))]), red());
    let blue = project.blue(&tinted(Changes::default(), red()), &changes);
    let file = format!("kassets/variants/{}.toml", blue.file);
    let file = project.path(&file);
    let kept = fs::read_to_string(&file).unwrap();
    fs::write(&file, kept.replace(OLD_NAME, "lamp.kasset")).unwrap();

    let said = project.said(&[OLD_NAME, "lamp.kasset"]);
    let line = format!("given: {}.toml: high = 4", blue.file);
    assert!(said.contains(&line), "{said:?}");
    assert_eq!(project.tried_on(&blue), changes);
}

/// It is all that is seen: what would not be in it would be taken away from the variant by `Keep`.
#[test]
fn the_trial_of_a_variant_keeps_what_the_variant_says() {
    let project = Project::new();
    let kept = |all: &[(&str, Given)]| tinted(settings(all), object("lamp/shade"));
    let arm = ("arm", Given::Number(1.0));
    let changes = kept(&[arm.clone(), ("high", Given::Number(4.0))]);
    let blue = project.blue(&kept(&[arm]), &changes);

    let said = project.said(&[OLD_NAME, "lamp.kasset"]);
    assert_eq!(said[0], "lamp.kasset: 1 variant, 1 trial");
    for what in ["arm = 1", "object `lamp/shade`: tint #010203"] {
        let start = format!("waits: {}.toml: {what}: ", blue.file);
        let is_said = said.iter().any(|line| line.starts_with(&start));
        assert!(is_said, "{what}: {said:?}");
    }
    assert_eq!(project.tried_on(&blue), changes);
}

#[test]
fn a_trial_that_makes_the_script_fail_stops_nothing() {
    let project = Project::new();
    let make = "make = function(s)\n";
    let fails = format!("{make}\t\tif s.high == 5 then error('no lamp is so high') end\n");
    fs::write(project.path("lamp.kasset"), LAMP.replace(make, &fails)).unwrap();
    let high = |high: f64| settings(&[("high", Given::Number(high))]);
    let blue = project.blue(&tinted(Changes::default(), red()), &high(4.0));
    project.tries(OLD_NAME, &high(5.0));

    let (said, warned) = project.warned(&[OLD_NAME, "lamp.kasset"]);
    assert_eq!(said[0], "lamp.kasset: 1 variant, 2 trials");
    assert_eq!(warned.len(), 1, "{warned:?}");
    let what = "what waits of what is tried on it cannot be told";
    assert!(warned[0].contains(what), "{warned:?}");
    assert!(warned[0].contains("no lamp is so high"), "{warned:?}");
    assert_eq!(project.tried("lamp.kasset"), high(5.0));
    assert_eq!(project.tried_on(&blue), high(4.0));

    // One that never runs takes it too.
    fs::write(project.path("broken.kasset"), "return ka.model(").unwrap();
    project.tries(OLD_LAMP, &high(4.0));
    let (_, warned) = project.warned(&[OLD_LAMP, "broken.kasset"]);
    assert!(warned[0].contains("cannot be told"), "{warned:?}");
    assert_eq!(project.tried("broken.kasset"), high(4.0));
}

#[test]
fn a_script_that_is_not_named_takes_all_and_does_not_run() {
    let project = Project::new();
    fs::write(project.path("lamp.kasset"), "error('it ran')").unwrap();
    let changes = settings(&[("high", Given::Number(4.0))]);
    let blue = project.blue(&tinted(Changes::default(), red()), &changes);
    let (said, warned) = project.warned(&[OLD_NAME]);
    assert_eq!(said[0], "lamp.kasset: 1 variant, 1 trial");
    assert_eq!(warned.len(), 1, "{warned:?}");
    let how = "`ka inspect lamp.kasset --trial` tells it";
    assert!(warned[0].contains(how), "{warned:?}");
    assert!(!warned[0].contains("it ran"), "{warned:?}");
    assert_eq!(project.tried_on(&blue), changes);
}

#[test]
fn the_variants_go_when_the_model_has_a_trial_of_its_own() {
    let project = Project::new();
    let high = |high: f64| settings(&[("high", Given::Number(high))]);
    let blue = project.blue(&tinted(Changes::default(), red()), &high(4.0));
    project.tries(OLD_NAME, &high(3.5));
    project.tries("lamp.kasset", &high(5.0));

    let output = project.give(&[OLD_NAME, "lamp.kasset", "--json"]);
    let (told, warned) = (document(&output), text(&output.stderr));
    assert_eq!(
        (&told["has_stayed"], &told["trials"]),
        (&json!(true), &json!(1))
    );
    let tried = json!([{"variant": blue.file, "what": "high = 4", "waits": null}]);
    assert_eq!(told["tried"], tried);
    let stays = "what was tried on it stays with the one that is gone";
    assert!(warned.contains(stays), "{warned}");
    assert_eq!(project.tried(OLD_NAME), high(3.5));
    assert_eq!(project.tried("lamp.kasset"), high(5.0));
    assert_eq!(project.tried_on(&blue), high(4.0));
}

#[test]
fn a_machine_that_stopped_in_between_is_ended_by_the_same_command() {
    let project = Project::new();
    let changes = settings(&[("high", Given::Number(4.0)), ("wide", Given::Number(2.0))]);
    project.tries(OLD_LAMP, &changes);
    let (old, text) = project.files().pop_first().unwrap();
    let said = project.said(&[OLD_LAMP, "lamp.kasset"]);
    let after = project.files();
    // The new one is written, and the old one is there still.
    fs::write(&old, text).unwrap();
    assert_eq!(project.said(&[OLD_LAMP, "lamp.kasset"]), said);
    assert_eq!(project.files(), after);
}

#[test]
fn a_wrong_value_goes_with_the_rest_and_is_said() {
    let project = Project::new();
    let changes = tinted(settings(&[("wide", Given::Number(2.0))]), red());
    project.tries(OLD_LAMP, &changes);
    let (file, text) = project.files().pop_first().unwrap();
    let tint = "tint = \"#010203\"\n";
    assert!(text.contains(tint), "{text}");
    let text = text.replace(tint, &format!("{tint}metallic = 7\n"));
    fs::write(&file, &text).unwrap();

    let (_, warned) = project.warned(&[OLD_LAMP, "lamp.kasset"]);
    let (file, now) = project.files().pop_first().unwrap();
    assert_eq!(now, text.replace("lamp.luau", "lamp.kasset"));
    // By the file that has it now.
    assert_eq!(warned.len(), 1, "{warned:?}");
    assert!(warned[0].contains(file.to_str().unwrap()), "{warned:?}");
}

#[test]
fn a_picture_that_is_not_found_from_the_new_place_is_said() {
    let project = Project::new();
    let worn = |picture: &str| {
        let picture = TextureFile::inside(Path::new(picture)).unwrap();
        let worn = Worn::new(BTreeMap::from([(Role::Colour, picture)]));
        let settings = Settings {
            texture: Some(Said::To(worn.unwrap())),
            ..Settings::default()
        };
        let mut changes = Changes::default();
        changes.put(red(), settings);
        changes
    };
    fs::write(project.path("wood.png"), "wood").unwrap();
    project.tries(OLD_LAMP, &worn("wood.png"));
    // It is there: nothing is said of it.
    project.said(&[OLD_LAMP, "lamp.kasset"]);

    // The whole folder has another name, and the trial has the paths of before.
    fs::create_dir(project.path("before")).unwrap();
    fs::write(project.path("before/lamp.luau"), LAMP).unwrap();
    fs::write(project.path("before/wood.png"), "wood").unwrap();
    let before = Folder::open(&project.path("before")).unwrap();
    let trial = project.trials();
    let trial = trial.open(&before, &project.path("before/lamp.luau"));
    let trial = trial.unwrap().file;
    trial.give(worn("wood.png"));
    trial.write().unwrap();
    fs::rename(project.path("before"), project.path("after")).unwrap();
    let new = project.path("after/lamp.kasset");
    fs::rename(project.path("after/lamp.luau"), new).unwrap();
    let (_, warned) = project.warned(&["before/lamp.luau", "after/lamp.kasset"]);
    assert_eq!(warned.len(), 1, "{warned:?}");
    let what = "a picture that is tried is not there: before/wood.png";
    assert!(warned[0].contains(what), "{warned:?}");
}

/// A script is run for each.
#[test]
fn no_more_than_twenty_trials_are_looked_at_and_all_go() {
    let project = Project::new();
    let (trials, opened) = (project.trials(), project.opened());
    for variant in 0..21 {
        let old = project.path(OLD_LAMP);
        let trial = trials.open_left(&opened, &old, &format!("blue-{variant}"));
        let trial = trial.unwrap().file;
        trial.give(settings(&[("wide", Given::Number(2.0))]));
        trial.write().unwrap();
    }
    let (said, warned) = project.warned(&[OLD_LAMP, "lamp.kasset"]);
    assert_eq!(said[0], "lamp.kasset: 21 trials");
    let waits = said.iter().filter(|line| line.starts_with("waits: "));
    assert_eq!((waits.count(), said.len()), (20, 22));
    assert_eq!(warned.len(), 1, "{warned:?}");
    assert!(warned[0].contains("20 of the 21 trials"), "{warned:?}");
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
        assert!(why.contains("outside"), "{why}");
    }
    let odd = OsStr::from_bytes(b"lamp-\xff.luau");
    project.refused(&[odd, OsStr::new("lamp.kasset")], 3);
    let odd = OsStr::from_bytes(b"lamp-\xff.kasset");
    fs::write(project.path("").join(odd), LAMP).unwrap();
    project.refused(&[OsStr::new(OLD_LAMP), odd], 3);
}

/// Names with a space, a quote or a dash first are typed as a shell takes them, and another folder is given again.
#[test]
fn the_command_for_a_model_that_is_gone_is_typed_as_a_shell_takes_it() {
    let project = Project::new();
    let high = settings(&[("high", Given::Number(4.0))]);
    for (old, new, command) in [
        (
            "it's lamp.luau",
            "it's lamp.kasset",
            r"ka variants give 'it'\''s lamp.luau' 'it'\''s lamp.kasset'",
        ),
        (
            "-lamp.luau",
            "-lamp.kasset",
            "ka variants give ./-lamp.luau ./-lamp.kasset",
        ),
    ] {
        fs::write(project.path(new), LAMP).unwrap();
        project.tries(old, &high);
        let asked = format!("./{new}");
        let why = project.refused(&[asked.as_str()], 2);
        assert!(why.lines().any(|it| it.ends_with(command)), "{why}");
        let why = project.refused(&[asked.as_str(), "--folder", "."], 2);
        let is_given = |it: &str| it.contains("ka variants give") && it.ends_with(" --folder .");
        assert!(why.lines().any(is_given), "{why}");
    }
}

/// The lamp was renamed, and the new name alone is asked for: what the project keeps for each model that is gone is
/// said, with the command that gives it. Nothing is written.
#[test]
fn the_new_name_alone_says_what_is_kept_for_models_that_are_gone() {
    let project = Project::new();
    let high = settings(&[("high", Given::Number(4.0))]);
    project.blue(&tinted(Changes::default(), red()), &high);
    project.tries(OLD_LAMP, &high);
    let why = project.refused(&["lamp.kasset"], 2);
    assert!(why.contains("nothing is tried on it"), "{why}");
    let lines: Vec<&str> = why.lines().collect();
    for wanted in [
        "a trial is for lamp.luau, which is not there: ka variants give lamp.luau lamp.kasset",
        "Blue and a trial are for old.kasset, which is not there",
        "to give what is kept for one of them: ka variants give <the old name> lamp.kasset",
    ] {
        assert!(lines.iter().any(|it| it.ends_with(wanted)), "{why}");
    }
    let first = lines.iter().position(|it| it.contains("lamp.luau, which"));
    let second = lines.iter().position(|it| it.contains("old.kasset, which"));
    assert!(first < second, "{why}");
}

/// Of many models that are gone, the one whose name is near the new one is said first, with the command, whatever its
/// place among the others: they are named, five in all, and how to give theirs is said once.
#[test]
fn the_new_name_alone_says_first_the_model_that_was_likely_renamed() {
    let project = Project::new();
    let high = settings(&[("high", Given::Number(4.0))]);
    for old in ["a1", "a2", "a3", "a4", "a5", "a6", "lamps"] {
        project.tries(&format!("{old}.luau"), &high);
    }
    let why = project.refused(&["lamp.kasset"], 2);
    let lines: Vec<&str> = why.lines().collect();
    let renamed =
        "a trial is for lamps.luau, which is not there: ka variants give lamps.luau lamp.kasset";
    let first = lines.iter().position(|it| it.ends_with(renamed));
    let other = lines
        .iter()
        .position(|it| it.ends_with("for a1.luau, which is not there"));
    assert!(first.is_some() && first < other, "{why}");
    assert!(lines.iter().any(|it| it.ends_with("and 2 more")), "{why}");
    let how = "ka variants give <the old name> lamp.kasset";
    assert!(lines.iter().any(|it| it.ends_with(how)), "{why}");
    assert!(
        !why.contains("a5.luau") && !why.contains("give a1"),
        "{why}"
    );
}

/// The commands are whole, as a shell takes them, with the path of the model that has a trial already.
#[test]
fn give_says_the_command_that_ends_a_trial() {
    let project = Project::new();
    let new = "it's lamp.kasset";
    fs::write(project.path(new), LAMP).unwrap();
    project.tries(OLD_LAMP, &settings(&[("high", Given::Number(4.0))]));
    project.tries(new, &settings(&[("high", Given::Number(5.0))]));
    let why = project.refused(&[OLD_LAMP, new], 2);
    let keep = r"ka variants keep 'it'\''s lamp.kasset' <name>";
    let reset = r"ka variants reset 'it'\''s lamp.kasset'";
    assert!(why.lines().any(|it| it.ends_with(keep)), "{why}");
    assert!(why.lines().any(|it| it.ends_with(reset)), "{why}");

    // The first one, with a name, keeps it: the trial can then be given.
    let binary = Path::new(env!("CARGO_BIN_EXE_kassets"));
    let mut command = command(binary, &project.path(""), &project.home);
    let kept = command.args(["variants", "keep", new, "Tall"]).output();
    let kept = kept.expect("kassets starts");
    assert_eq!(kept.status.code(), Some(0), "{}", text(&kept.stderr));
    let variants = Variants::of(&project.opened()).unwrap();
    let tall = &variants.list().unwrap().variants[0];
    let tall = variants.open(&tall.file).unwrap();
    assert_eq!(tall.changes, settings(&[("high", Given::Number(5.0))]));
    let said = project.said(&[OLD_LAMP, new]);
    assert!(said.contains(&"given: high = 4".to_owned()), "{said:?}");
    assert_eq!(
        project.tried(new),
        settings(&[("high", Given::Number(4.0))])
    );
}

/// The trial of a variant that the other model does not have: `--variant` would not find it.
#[test]
fn give_names_no_variant_that_the_other_model_does_not_have() {
    let project = Project::new();
    let high = |value| settings(&[("high", Given::Number(value))]);
    let variants = Variants::of(&project.opened()).unwrap();
    let lamp = project.path("lamp.kasset");
    let blue = variants.keep(&lamp, "Blue", &high(4.0)).unwrap();
    let on_new = project.trials().open_on(&project.opened(), &blue).unwrap();
    on_new.file.give(high(5.0));
    on_new.file.write().unwrap();
    let old = project.path(OLD_NAME);
    let left = project
        .trials()
        .open_left(&project.opened(), &old, &blue.file);
    let left = left.unwrap();
    left.file.give(high(6.0));
    left.file.write().unwrap();
    variants.delete(&blue).unwrap();

    let why = project.refused(&[OLD_NAME, "lamp.kasset"], 2);
    assert!(!why.contains("--variant"), "{why}");
    assert!(why.contains("is ended in the window"), "{why}");
}

/// Variants are given, and a trial stays with the model that is gone: the commands that end the other are said.
#[test]
fn give_says_the_commands_that_end_a_trial_that_stays() {
    let project = Project::new();
    let high = |value| settings(&[("high", Given::Number(value))]);
    project.blue(&high(4.0), &high(5.0));
    project.tries(OLD_NAME, &high(3.5));
    project.tries("lamp.kasset", &high(6.0));

    let (_, warned) = project.warned(&[OLD_NAME, "lamp.kasset"]);
    let says = |end: &str| warned.iter().any(|it| it.ends_with(end));
    assert!(
        warned
            .iter()
            .any(|it| it.contains("stays with the one that is gone")),
        "{warned:?}"
    );
    assert!(says("ka variants keep lamp.kasset <name>"), "{warned:?}");
    assert!(says("ka variants reset lamp.kasset"), "{warned:?}");
    assert_eq!(project.tried("lamp.kasset"), high(6.0));
}

/// The trial of a variant that both have: its commands name it, and keep the folder that was given.
#[test]
fn give_says_the_commands_for_a_variant_with_the_folder() {
    let project = Project::new();
    let high = |value| settings(&[("high", Given::Number(value))]);
    let variants = Variants::of(&project.opened()).unwrap();
    let blue = variants.keep(&project.path("lamp.kasset"), "Blue", &high(4.0));
    let blue = blue.unwrap();
    let on_new = project.trials().open_on(&project.opened(), &blue).unwrap();
    on_new.file.give(high(5.0));
    on_new.file.write().unwrap();
    let old = project.path(OLD_NAME);
    let left = project
        .trials()
        .open_left(&project.opened(), &old, &blue.file);
    let left = left.unwrap();
    left.file.give(high(6.0));
    left.file.write().unwrap();

    let why = project.refused(&[OLD_NAME, "lamp.kasset", "--folder", "."], 2);
    let on = format!("--variant {}.toml --folder .", blue.file);
    let says = |command: &str| {
        let mut lines = why.lines();
        lines.any(|it| it.contains(command) && it.ends_with(&on))
    };
    assert!(says("ka variants keep "), "{why}");
    assert!(says("ka variants reset "), "{why}");
}
