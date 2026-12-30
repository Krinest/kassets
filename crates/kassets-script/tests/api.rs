//! What is said of the functions is what they do: `FUNCTIONS` is what `ka api` shows.

mod common;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

use common::{Project, holding};
use kassets_script::ScriptErrorKind;
use kassets_script::api::{FUNCTIONS, Without, types};

/// The file of each example, by its name.
fn examples() -> Vec<(String, &'static str)> {
    let all: BTreeSet<_> = FUNCTIONS.iter().map(|it| it.example).collect();
    let named = |(index, text)| (format!("example_{index}.luau"), text);
    all.into_iter().enumerate().map(named).collect()
}

#[test]
fn the_mistakes_are_said_as_the_functions_say_them() {
    for function in FUNCTIONS {
        for mistake in function.errors {
            let writes = mistake.writes;
            let script = format!("local _ = {writes}\nreturn nil");
            let error = common::error_of(&script);
            assert_eq!(error.kind, ScriptErrorKind::Failed, "{writes}: {error}");
            assert_eq!(error.what, mistake.says, "{writes}");
        }
    }
}

/// What is said to be used without an option is what is used: both give the same model.
#[test]
fn what_is_used_without_an_option_is_what_is_said() {
    let with = |function: &str, option: &str| match function {
        "box" => format!("ka.box(1, 1, 1, {{ {option} }})"),
        "swept" => format!(
            "ka.swept({{ {{ 0, 0, 0 }}, {{ 0, 1, 0 }} }}, {{ side = {{ 1, 0, 0 }}, width = 0.1, height = 0.1, {option} }})"
        ),
        "extruded" => format!("ka.extruded(ka.ring(1, 1, 0), 0.1, {{ {option} }})"),
        "ring" => format!("ka.extruded(ka.ring(1, 1, 0, {{ {option} }}), 0.1)"),
        "material" => format!("ka.box(1, 1, 1):paint(ka.material('it', {{ {option} }}))"),
        other => panic!("{other} is not tried"),
    };
    let model = |thing: &str| match holding(thing) {
        Ok(made) => format!("{:?}", made.reading.model),
        Err(error) => panic!("{thing}: {error}"),
    };
    let mut tried = 0;
    for function in FUNCTIONS {
        for entry in function.options {
            if let Without::Number(number) = entry.without {
                let option = format!("{} = {number}", entry.name);
                let (with, without) = (with(function.name, &option), with(function.name, ""));
                assert!(model(&with) == model(&without), "{with}");
                tried += 1;
            }
        }
    }
    assert!(tried > 5, "{tried}");
}

#[test]
fn the_limits_are_those_that_are_said() {
    let within = holding("ka.extruded(ka.ring(1, 1, 0, { soft = 100 }), 1)");
    assert!(within.is_ok(), "{:?}", within.err());
    let ring = FUNCTIONS.iter().find(|it| it.name == "ring").unwrap();
    for entry in ring.options {
        let (min, max) = entry.kind.limits().unwrap();
        for over in [min - 1.0, max + 1.0] {
            let error = holding(&format!("ka.ring(1, 1, 0, {{ {} = {over} }})", entry.name));
            let what = error.unwrap_err().what;
            assert!(what.contains(&format!("from {min} to {max}")), "{what}");
        }
    }
}

struct Checked {
    is_right: bool,
    says: String,
}

/// Checks scripts against the types as an editor does. None where the checker is not.
fn checked(project: &Project, names: &[&str], new_solver: bool) -> Option<Checked> {
    let Some(checker) = env::var_os("KASSETS_LUAU_LSP") else {
        // CI installs it: tools/luau-lsp.sh.
        assert!(env::var_os("CI").is_none(), "luau-lsp is not there");
        return None;
    };
    let folder = project.around.path().join("project");
    let definitions = project.around.path().join("ka.d.luau");
    fs::write(&definitions, types()).unwrap();
    let output = Command::new(checker)
        .current_dir(folder)
        .args(["analyze", "--platform=standard"])
        .arg(format!("--flag:LuauSolverV2={new_solver}"))
        .arg(format!("--definitions={}", definitions.display()))
        .args(names)
        .output()
        .unwrap();
    let [out, err] = [output.stdout, output.stderr].map(|it| String::from_utf8(it).unwrap());
    Some(Checked {
        is_right: output.status.success(),
        says: format!("{out}{err}"),
    })
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// With the scripts it asks for, that of the shelf and the examples, by both checkers of Luau.
#[test]
fn the_demo_chair_is_right_against_the_types() {
    let project = Project::new(&[]);
    let mut names = Vec::new();
    for folder in ["assets/demo", "assets/demo/corner", "docs/scripts"] {
        for file in fs::read_dir(root().join(folder)).unwrap() {
            let path = file.unwrap().path();
            let name = path.file_name().unwrap().to_str().unwrap();
            // The checker opens no `.kasset`. Under this name, `require("./chair.kasset")` finds it,
            // as Luau adds `.luau`.
            let name = match path.extension().and_then(|it| it.to_str()) {
                Some("luau") => format!("{folder}/{name}"),
                Some("kasset") => format!("{folder}/{name}.luau"),
                _ => continue,
            };
            project.write(&name, &fs::read(path).unwrap());
            names.push(name);
        }
    }
    assert!(names.contains(&"assets/demo/chair.kasset.luau".to_owned()));
    for (name, text) in examples() {
        project.write(&name, text.as_bytes());
        names.push(name);
    }
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    let mut wrong = String::new();
    for new_solver in [false, true] {
        let checked = checked(&project, &names, new_solver);
        if let Some(checked) = checked.filter(|it| !it.is_right) {
            wrong += &format!("new solver: {new_solver}\n{}", checked.says);
        }
    }
    assert!(wrong.is_empty(), "{wrong}");
}

/// What the document says that the types find, and what it says that only a run does.
#[test]
fn the_types_find_what_is_said_that_they_find() {
    let make = |s: &str, body: &str| {
        format!(
            "return ka.model({{ version = 1, make = function({s})\n\t{body}\n\treturn ka.point('a')\nend }})"
        )
    };
    let typed = "s: { width: number, arms: boolean }";
    let found = [
        "local _ = ka.bxo(1, 1, 1)".to_owned(),
        "local _ = ka.box(1, 1)".to_owned(),
        "local _ = ka.box(1, 1, 1, { rond = 0.1 })".to_owned(),
        "local _ = ka.box(1, 1, 1, { round = 'a' })".to_owned(),
        "local _ = ka.length('a', 1, { max = 1 })".to_owned(),
        "local _ = ka.material('a', { texture = { colour = './a.png' } })".to_owned(),
        "local _ = ka.box(1, 1, 1):paint('#8a5a3c')".to_owned(),
        "local _ = ka.box(1, 1, 1):named('a')".to_owned(),
        "local _ = ka.part('a', ka.box(1, 1, 1))".to_owned(),
        "local _ = ka.box(1, 1, 1):turn('up', 90)".to_owned(),
        "local _ = ka.box(1, 1, 1).move(0, 1, 0)".to_owned(),
        "local _ = ka.box(1, 1, 1):warp(function(x, y, z) return x, y end)".to_owned(),
        "return ka.model({ version = 1, make = function(s) return ka.box(1, 1, 1) end })"
            .to_owned(),
        make(typed, "local _ = s.widht"),
        make(typed, "local _ = s.arms * 2"),
    ];
    let not_found = [
        "local _ = ka.part('a', { ka.box(1, 1, 1), 'b' })".to_owned(),
        "local _ = ka.part('a', { ka.box(1, 1, 1), ka.point('b') })".to_owned(),
        "local all = { ka.point('b') }\nlocal _ = ka.part('a', all)".to_owned(),
        "local all = { ka.box(1, 1, 1) }\nlocal _ = ka.part('a', all)".to_owned(),
        make("s", "local _ = s.widht"),
        make(typed, "local _ = s.width * 2"),
        "local _ = ka.turned({ { 1 } })".to_owned(),
        "local _ = ka.box(1, 1, 1, { round = 2 })".to_owned(),
        "local _ = ka.material('a', { tint = 'brown' })".to_owned(),
        "print('it is not given')".to_owned(),
    ];
    let found = found.iter().map(|script| (script, true));
    for (script, is_found) in found.chain(not_found.iter().map(|script| (script, false))) {
        let project = Project::new(&[("main.luau", &format!("--!strict\n{script}\n"))]);
        for new_solver in [false, true] {
            if let Some(checked) = checked(&project, &["main.luau"], new_solver) {
                let says = checked.says;
                assert_eq!(
                    checked.is_right, !is_found,
                    "new solver: {new_solver}\n{script}\n{says}"
                );
            }
        }
    }
}
