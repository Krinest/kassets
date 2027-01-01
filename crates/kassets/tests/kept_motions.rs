//! What a command noted of the movements of a script is kept in the cache of the user, and taken by the next one
//! only when nothing that it was made from changed: through the real binary, with `KASSETS_TIMES`, which says
//! `kept` in the place of the runs of a movement. The door is noted in a moment, which a published build does
//! not keep: a build for tests is asked to keep it all the same.

// The models written by hand are of no use here: a script makes them.
#[allow(dead_code)]
mod common;

use std::fs::{self, File};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::thread;
use std::time::Duration;

use tempfile::TempDir;

use common::{command, text};

/// A door on a hinge, whose angle a helper may change, when it is there: in a folder of its own, whose names
/// the script may be told.
const DOOR: &str = "\
local found, swing = pcall(require, './parts/swing.luau')
local hinge = require('./hinge.luau')
return ka.model({
	version = 1,
	settings = { ka.angle('open', 30, { min = 0, max = 90 }) },
	motions = { ka.motion('open', 'open', 0, 90, { seconds = 2 }) },
	clips = 'file',
	make = function(s)
		local turn = s.open * hinge * (found and swing or 1)
		local door = ka.part('door', { ka.box(0.8, 2, 0.04):move(0.4, 1, 0) }):turn('y', -turn)
		return ka.part('frame', { ka.part('post', { ka.box(0.1, 2.2, 0.1) }), door:move(0.1, 0, 0) })
	end,
})
";

/// Always made for an engine.
const PROJECT: &str = "\
[engine.models]
\"door.kasset\" = \"always\"
";

/// What `KASSETS_TIMES` says of a movement that was not noted again.
const KEPT: &str = "door.kasset as written: open, kept";

struct Project {
    folder: TempDir,
    home: TempDir,
}

impl Project {
    /// A trusted one with the door.
    fn new() -> Self {
        let project = Self {
            folder: TempDir::new().unwrap(),
            home: TempDir::new().unwrap(),
        };
        project.put("kassets.toml", PROJECT);
        project.put("hinge.luau", "return 1.0");
        project.put("door.kasset", DOOR);
        assert_eq!(project.ka(&["trust"]).status.code(), Some(0));
        project
    }

    /// Long enough before the next command for the date of the file to say that it came before.
    fn put(&self, name: &str, content: &str) {
        let path = self.folder.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
        thread::sleep(Duration::from_millis(100));
    }

    fn ka(&self, args: &[&str]) -> Output {
        self.ka_keeping(args, true)
    }

    fn ka_keeping(&self, args: &[&str], keeps_all: bool) -> Output {
        let binary = Path::new(env!("CARGO_BIN_EXE_kassets"));
        let mut command = command(binary, self.folder.path(), &self.home);
        if keeps_all {
            command.env("KASSETS_TEST_KEEP_ALL", "1");
        }
        let output = command.env("KASSETS_TIMES", "1").args(args).output();
        let output = output.expect("kassets starts");
        println!("$ ka {}", args.join(" "));
        println!("{}{}", text(&output.stdout), text(&output.stderr));
        output
    }

    /// The files of the movements in the cache.
    fn kept(&self) -> Vec<PathBuf> {
        let folder = self.home.path().join("kassets/motions/3");
        let entries = fs::read_dir(folder).into_iter().flatten().flatten();
        let mut kept: Vec<PathBuf> = entries.map(|it| it.path()).collect();
        kept.sort();
        kept
    }

    /// The records of the exports, by their contents.
    fn records(&self) -> Vec<String> {
        let folder = self.folder.path().join("kassets/exports");
        let entries = fs::read_dir(folder).into_iter().flatten().flatten();
        let mut records: Vec<String> = entries
            .map(|it| text(&fs::read(it.path()).unwrap()))
            .collect();
        records.sort();
        records
    }
}

/// What the times say of each movement that was noted, or taken.
fn motions(output: &Output) -> Vec<String> {
    let lines = text(&output.stderr);
    let lines = lines.lines().filter_map(|line| {
        let (_, rest) = line.split_once(" ms ")?;
        let (kind, what) = rest.split_once("  ")?;
        (kind.trim() == "motion").then(|| what.trim().to_owned())
    });
    lines.collect()
}

#[track_caller]
fn is_kept(output: &Output) -> bool {
    let said = motions(output);
    assert!(!said.is_empty(), "no movement");
    said.iter().all(|it| it.ends_with(", kept"))
}

#[track_caller]
fn is_noted(output: &Output) -> bool {
    let said = motions(output);
    assert!(!said.is_empty(), "no movement");
    said.iter().all(|it| it.contains(" runs, "))
}

#[test]
fn a_movement_that_did_not_change_is_not_noted_again() {
    let project = Project::new();
    let first = project.ka(&["validate", "door.kasset"]);
    assert!(is_noted(&first));
    assert_eq!(project.kept().len(), 1);
    let again = project.ka(&["validate", "door.kasset"]);
    assert_eq!(motions(&again), [KEPT]);
    assert_eq!(text(&again.stdout), text(&first.stdout));
    assert_eq!(again.status.code(), first.status.code());

    let written = project.ka(&["export", "door.kasset"]);
    assert!(is_kept(&written));
    let glb = fs::read(project.folder.path().join("door.glb")).unwrap();
    let again = project.ka(&["export", "door.kasset"]);
    assert!(is_kept(&again));
    assert!(text(&again.stdout).contains("up to date already"));
    assert_eq!(
        fs::read(project.folder.path().join("door.glb")).unwrap(),
        glb
    );
}

/// A flap that reads nothing else, whose runs take less than the door's: the work of all of them, not the time on
/// the wall, is what is weighed, and that of the door may pass the bar on a slow machine.
const FLAP: &str = "\
return ka.model({
	version = 1,
	settings = { ka.angle('open', 0, { min = 0, max = 90 }) },
	motions = { ka.motion('open', 'open', 0, 90, { seconds = 1 }) },
	make = function(s)
		return ka.part('frame', { ka.part('flap', { ka.box(0.2, 0.2, 0.01) }):turn('x', s.open) })
	end,
})
";

#[test]
fn a_movement_noted_in_a_moment_is_not_kept() {
    let project = Project::new();
    project.put("flap.kasset", FLAP);
    let first = project.ka_keeping(&["validate", "flap.kasset"], false);
    assert!(is_noted(&first));
    assert_eq!(project.kept(), [] as [PathBuf; 0]);
    let again = project.ka_keeping(&["validate", "flap.kasset"], false);
    assert!(is_noted(&again));
    assert_eq!(text(&again.stdout), text(&first.stdout));
}

#[test]
fn an_export_after_a_validate_notes_nothing_again() {
    let project = Project::new();
    assert!(is_noted(&project.ka(&["validate", "door.kasset"])));
    // The clips of an export are the movement that was validated.
    assert!(is_kept(&project.ka(&["export", "door.kasset"])));
    assert!(is_kept(&project.ka(&[
        "inspect",
        "door.kasset",
        "--motions"
    ])));
}

#[test]
fn a_build_after_a_build_notes_nothing_again() {
    let project = Project::new();
    assert!(is_noted(&project.ka(&["validate", "door.kasset"])));
    // A build runs each value on the grid of its key, as `Setting::on_step` says: another model, whose
    // movement is kept for the next build.
    let build = ["export", "--all", "--engine"];
    assert!(is_noted(&project.ka(&build)));
    let again = project.ka(&build);
    assert_eq!(again.status.code(), Some(0));
    assert!(is_kept(&again));
    assert!(is_kept(&project.ka(&["validate", "door.kasset"])));
}

#[test]
fn an_export_from_the_cache_records_what_one_without_it_records() {
    let project = Project::new();
    assert!(is_noted(&project.ka(&["export", "door.kasset"])));
    let records = project.records();
    assert_eq!(records.len(), 1);
    fs::remove_file(project.folder.path().join("door.glb")).unwrap();
    fs::remove_dir_all(project.folder.path().join("kassets/exports")).unwrap();
    assert!(is_kept(&project.ka(&["export", "door.kasset"])));
    assert_eq!(project.records(), records);
}

#[test]
fn a_change_in_what_the_script_reads_notes_it_again() {
    let project = Project::new();
    let first = project.ka(&["validate", "door.kasset", "--json"]);
    assert!(is_noted(&first));
    // As many bytes, and the date it had: only its content tells it.
    let hinge = project.folder.path().join("hinge.luau");
    let date = fs::metadata(&hinge).unwrap().modified().unwrap();
    fs::write(&hinge, "return 0.5").unwrap();
    let file = File::options().write(true).open(&hinge).unwrap();
    file.set_modified(date).unwrap();
    thread::sleep(Duration::from_millis(100));
    let changed = project.ka(&["validate", "door.kasset", "--json"]);
    assert!(is_noted(&changed));
    assert!(is_kept(&project.ka(&["validate", "door.kasset", "--json"])));

    // One entry for a movement as it is asked: the one before is gone, and never taken for this one.
    project.put("hinge.luau", "return 1.0");
    let back = project.ka(&["validate", "door.kasset", "--json"]);
    assert!(is_noted(&back));
    assert_eq!(text(&back.stdout), text(&first.stdout));
}

#[test]
fn a_file_that_comes_where_nothing_was_found_notes_it_again() {
    let project = Project::new();
    assert!(is_noted(&project.ka(&["validate", "door.kasset"])));
    assert!(is_kept(&project.ka(&["validate", "door.kasset"])));
    project.put("parts/swing.luau", "return 0.5");
    assert!(is_noted(&project.ka(&["validate", "door.kasset"])));
    assert!(is_kept(&project.ka(&["validate", "door.kasset"])));
    // Gone again: what read it is not what finds nothing.
    fs::remove_file(project.folder.path().join("parts/swing.luau")).unwrap();
    assert!(is_noted(&project.ka(&["validate", "door.kasset"])));
    assert!(is_kept(&project.ka(&["validate", "door.kasset"])));
    // Another name beside it, which the script may be told, is another folder.
    project.put("parts/swings.luau", "return 0.5");
    assert!(is_noted(&project.ka(&["validate", "door.kasset"])));
}

/// What is done to an entry, and what does it.
type Damage = (&'static str, fn(&Path));

#[test]
fn a_cache_that_cannot_be_read_is_as_if_not_there() {
    let project = Project::new();
    let first = project.ka(&["validate", "door.kasset"]);
    assert!(is_noted(&first));
    let [entry] = project.kept().try_into().unwrap();
    let damages: [Damage; 4] = [
        ("cut", |entry| {
            let length = fs::metadata(entry).unwrap().len();
            File::options()
                .write(true)
                .open(entry)
                .unwrap()
                .set_len(length / 2)
                .unwrap();
        }),
        ("a byte changed", |entry| {
            let mut bytes = fs::read(entry).unwrap();
            let at = bytes.len() - 5;
            bytes[at] ^= 1;
            fs::write(entry, bytes).unwrap();
        }),
        ("of gigabytes", |entry| {
            File::options()
                .write(true)
                .open(entry)
                .unwrap()
                .set_len(3 << 30)
                .unwrap();
        }),
        ("a folder", |entry| {
            fs::remove_file(entry).unwrap();
            fs::create_dir(entry).unwrap();
        }),
    ];
    for (damage, done) in damages {
        done(&entry);
        let again = project.ka(&["validate", "door.kasset"]);
        assert!(is_noted(&again), "{damage}");
        assert_eq!(text(&again.stdout), text(&first.stdout), "{damage}");
    }
    // Nothing can be written: the command goes on all the same.
    fs::remove_dir(&entry).unwrap();
    let folder = entry.parent().unwrap();
    fs::set_permissions(folder, fs::Permissions::from_mode(0o500)).unwrap();
    let again = project.ka(&["validate", "door.kasset"]);
    let again_after = project.ka(&["validate", "door.kasset"]);
    fs::set_permissions(folder, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(is_noted(&again) && is_noted(&again_after));
    assert_eq!(text(&again_after.stdout), text(&first.stdout));
    assert_eq!(again_after.status.code(), first.status.code());
}

#[test]
fn an_untrusted_project_gets_nothing_from_the_cache() {
    let project = Project::new();
    assert!(is_noted(&project.ka(&["validate", "door.kasset"])));
    let kept = project.kept();
    let dates = |kept: &[PathBuf]| -> Vec<_> {
        let dates = kept
            .iter()
            .map(|it| fs::metadata(it).unwrap().modified().unwrap());
        dates.collect()
    };
    let before = dates(&kept);
    assert_eq!(project.ka(&["trust", "--remove"]).status.code(), Some(0));
    // A script that is named runs, as it would have without a cache: nothing is read, nothing is written.
    assert!(is_noted(&project.ka(&["validate", "door.kasset"])));
    assert!(is_noted(&project.ka(&[
        "inspect",
        "door.kasset",
        "--motions"
    ])));
    assert_eq!(project.kept(), kept);
    assert_eq!(dates(&kept), before);

    assert_eq!(project.ka(&["trust"]).status.code(), Some(0));
    assert!(is_kept(&project.ka(&["validate", "door.kasset"])));
}
