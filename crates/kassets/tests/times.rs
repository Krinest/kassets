//! Where the time of a command goes, with `KASSETS_TIMES`: through the real binary, on scripts written here.
//! No test reads a time: only what the lines are, and where.

// The models written by hand are of no use here: a script makes them.
#[allow(dead_code)]
mod common;

use std::fs;
use std::path::Path;
use std::process::Output;

use tempfile::TempDir;

use common::{command, text};

/// A door on a hinge, which opens: validated, it is run at rest, along its movement, and at each end of
/// its setting.
const DOOR: &str = "\
return ka.model({
	version = 1,
	settings = { ka.angle('open', 30, { min = 0, max = 90 }) },
	motions = { ka.motion('open', 'open', 0, 90, { seconds = 2 }) },
	clips = 'file',
	make = function(s)
		local door = ka.part('door', { ka.box(0.8, 2, 0.04):move(0.4, 1, 0) }):turn('y', -s.open)
		return ka.part('frame', { ka.part('post', { ka.box(0.1, 2.2, 0.1) }), door:move(0.1, 0, 0) })
	end,
})
";

/// A lamp that does not move.
const LAMP: &str = "\
return ka.model({ version = 1, make = function()
	return ka.part('lamp', { ka.box(0.1, 3, 0.1):move(0, 1.5, 0) })
end })
";

/// Both are always made for an engine.
const PROJECT: &str = "\
[engine.models]
\"door.kasset\" = \"always\"
\"lamp.kasset\" = \"always\"
";

fn project() -> TempDir {
    let project = TempDir::new().unwrap();
    for (name, content) in [
        ("kassets.toml", PROJECT),
        ("door.kasset", DOOR),
        ("lamp.kasset", LAMP),
    ] {
        fs::write(project.path().join(name), content).unwrap();
    }
    project
}

fn ka(project: &Path, args: &[&str], timed: bool) -> Output {
    let home = TempDir::new().unwrap();
    let binary = Path::new(env!("CARGO_BIN_EXE_kassets"));
    let mut command = command(binary, project, &home);
    if timed {
        command.env("KASSETS_TIMES", "1");
    }
    command.args(args).output().expect("kassets starts")
}

/// A line of the times: its kind, and what it was for.
#[derive(Debug, PartialEq)]
struct Line {
    kind: String,
    what: String,
}

/// The lines of the times on an output, without their milliseconds, and the last one, which has the whole.
fn lines(bytes: &[u8]) -> (Vec<Line>, Option<String>) {
    let mut lines = Vec::new();
    let mut whole = None;
    for line in text(bytes).lines() {
        let Some((ms, rest)) = line.split_once(" ms ") else {
            continue;
        };
        if ms.trim().parse::<f64>().is_err() {
            continue;
        }
        if rest.starts_with("in all; ") {
            whole = Some(rest.to_owned());
            continue;
        }
        let (kind, what) = rest.split_once("  ").unwrap_or((rest, ""));
        // Those that the runs of a movement add up to are a time too.
        let work = what.strip_suffix(" ms of work");
        let what = match work.and_then(|it| it.rsplit_once(' ')) {
            Some((before, _)) => format!("{before} … ms of work"),
            None => what.to_owned(),
        };
        lines.push(Line {
            kind: kind.trim().to_owned(),
            what: what.trim().to_owned(),
        });
    }
    (lines, whole)
}

fn has(lines: &[Line], kind: &str, what: &str) -> bool {
    lines.iter().any(|it| it.kind == kind && it.what == what)
}

#[test]
fn a_command_says_where_its_time_went() {
    let project = project();
    let output = ka(project.path(), &["validate", "door.kasset"], true);
    let (said, whole) = lines(&output.stderr);
    assert!(has(&said, "script", "door.kasset as written"), "{said:?}");
    for open in [0, 90] {
        let what = format!("door.kasset with open = {open}");
        assert!(has(&said, "script", &what), "{said:?}");
    }
    let motion = said.iter().find(|it| it.kind == "motion");
    let motion = motion.unwrap_or_else(|| panic!("{said:?}"));
    assert!(motion.what.starts_with("door.kasset as written: open, "));
    assert!(motion.what.contains(" runs, "), "{motion:?}");
    assert!(motion.what.ends_with(" ms of work"), "{motion:?}");
    assert!(has(&said, "checks", "door.kasset as written"), "{said:?}");
    assert!(has(&said, "planes", "door.kasset as written"), "{said:?}");
    assert_eq!(said.last().map(|it| it.kind.as_str()), Some("the rest"));
    let whole = whole.unwrap_or_else(|| panic!("{}", text(&output.stderr)));
    assert!(whole.contains("the largest: "), "{whole}");
    // The milliseconds are aligned, and the last line is the whole.
    let stderr = text(&output.stderr);
    let timed: Vec<&str> = stderr.lines().filter(|it| it.contains(" ms ")).collect();
    let column = timed.iter().map(|it| it.find(" ms ")).collect::<Vec<_>>();
    assert!(column.windows(2).all(|it| it[0] == it[1]), "{stderr}");
    assert!(stderr.trim_end().ends_with(&whole), "{stderr}");

    let output = ka(project.path(), &["inspect", "door.kasset"], true);
    let (said, _) = lines(&output.stderr);
    assert!(has(&said, "script", "door.kasset as written"), "{said:?}");

    let output = ka(project.path(), &["export", "door.kasset"], true);
    let (said, _) = lines(&output.stderr);
    assert!(said.iter().any(|it| it.kind == "written"), "{said:?}");

    let args = ["render", "door.kasset", "--output", "door.png"];
    let output = ka(project.path(), &args, true);
    let (said, _) = lines(&output.stderr);
    assert!(said.iter().any(|it| it.kind == "prepared"), "{said:?}");
    assert!(said.iter().any(|it| it.kind == "picture"), "{said:?}");
    assert!(has(&said, "written", "door.kasset as written"), "{said:?}");

    let args = ["export", "--all", "--engine", "--trust"];
    let output = ka(project.path(), &args, true);
    let (said, _) = lines(&output.stderr);
    assert!(has(&said, "script", "lamp.kasset as written"), "{said:?}");
    assert!(said.iter().any(|it| it.kind == "pieces"), "{said:?}");
    assert!(has(&said, "written", "the build"), "{said:?}");
    // Two models are made on two threads: the lines are in the same order all the same.
    let again = ka(project.path(), &args, true);
    assert_eq!(lines(&again.stderr).0, said);
}

#[test]
fn the_times_are_on_the_error_output_only() {
    let project = project();
    for args in [
        &["validate", "door.kasset"][..],
        &["validate", "door.kasset", "--json"],
        &["inspect", "door.kasset", "--json"],
    ] {
        let timed = ka(project.path(), args, true);
        let untimed = ka(project.path(), args, false);
        assert_eq!(text(&timed.stdout), text(&untimed.stdout), "{args:?}");
        assert_eq!(timed.status.code(), untimed.status.code(), "{args:?}");
        assert!(lines(&timed.stdout).0.is_empty(), "{args:?}");
        assert!(lines(&timed.stdout).1.is_none(), "{args:?}");
        assert!(lines(&timed.stderr).1.is_some(), "{args:?}");
    }
}

#[test]
fn a_configuration_made_twice_is_said_twice() {
    let project = project();
    // Once to be written, once more for the clips of its movement.
    let output = ka(project.path(), &["export", "door.kasset"], true);
    let (said, _) = lines(&output.stderr);
    let at_rest = said.iter().filter(|it| it.kind == "script");
    let at_rest = at_rest.filter(|it| it.what == "door.kasset as written");
    assert_eq!(at_rest.count(), 2, "{said:?}");
}

#[test]
fn without_the_variable_nothing_is_said() {
    let project = project();
    for args in [
        &["validate", "door.kasset"][..],
        &["inspect", "door.kasset"],
        &["export", "door.kasset"],
        &["export", "--all", "--engine", "--trust"],
    ] {
        let output = ka(project.path(), args, false);
        let (said, whole) = lines(&output.stderr);
        assert!(said.is_empty(), "{args:?}: {said:?}");
        assert!(whole.is_none(), "{args:?}");
    }
}
