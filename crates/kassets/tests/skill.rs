//! The skill for the agents that write models: what it shows is run, so that it does not grow old in silence.

#[allow(dead_code)]
mod common;

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use serde_json::json;
use tempfile::TempDir;

use common::{demo, document, run, text};

/// In the order they are read: a command may need what one before it wrote.
fn pages() -> Vec<String> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skills/kassets");
    let names = [
        "SKILL.md",
        "writing.md",
        "looking.md",
        "assemblies.md",
        "placing.md",
        "breaking.md",
        "engine.md",
    ];
    let there = fs::read_dir(&folder).unwrap().count();
    assert_eq!(there, names.len(), "a page that no test reads");
    let pages = names.map(|name| fs::read_to_string(folder.join(name)).unwrap());
    pages.into()
}

/// The blocks of one language, whole.
fn blocks<'a>(page: &'a str, language: &str) -> Vec<&'a str> {
    let start = format!("```{language}\n");
    let after = page.split(start.as_str()).skip(1);
    after.map(|it| it.split("```").next().unwrap()).collect()
}

/// A project with every script of the skill, what a page has it say, and the picture that its commands name.
fn project() -> (TempDir, Vec<String>) {
    let project = TempDir::new().unwrap();
    let mut names = Vec::new();
    for page in pages() {
        for script in blocks(&page, "lua") {
            // Its second line says its name.
            let name = script.lines().nth(1).unwrap();
            let name = name.trim_start_matches("-- ").split(':').next().unwrap();
            assert!(
                name.ends_with(".kasset") || name.ends_with(".luau"),
                "{name}"
            );
            fs::write(project.path().join(name), script).unwrap();
            names.push(name.to_owned());
        }
        let mut says = blocks(&page, "toml").into_iter();
        if let Some(modules) = says.find(|it| it.starts_with("[modules]")) {
            fs::write(project.path().join("kassets.toml"), modules).unwrap();
        }
    }
    let picture = demo().join("textures/fabric_basecolor.png");
    fs::copy(picture, project.path().join("photo.png")).unwrap();
    (project, names)
}

#[test]
fn the_scripts_of_the_skill_make_their_models() {
    let (project, names) = project();
    assert_eq!(
        names,
        [
            "bench.kasset",
            "chest.kasset",
            "meeting_place.kasset",
            "hutch.kasset"
        ]
    );
    for name in names {
        let output = run(project.path(), &["validate", &name, "--json"]);
        let found = document(&output);
        assert_eq!(found["models"][0]["findings"], json!([]), "{found:#}");
        assert_eq!(output.status.code(), Some(0), "{name}");
    }
}

/// An agent is given the description alone, then reads the first page: both have to say it, and where it is taught.
#[test]
fn the_skill_says_what_breaks_holds_and_hangs() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skills/kassets");
    let read = |name: &str| fs::read_to_string(folder.join(name)).unwrap();
    let first = read("SKILL.md");
    let description = first.lines().find(|it| it.starts_with("description: "));
    let description = description.unwrap();
    for word in ["breaks", "hinges", "hangs", "rope"] {
        assert!(description.contains(word), "{word}: {description}");
    }
    // Before the shapes are made.
    let steps = first.split_once("## The way").unwrap().1;
    let before = steps.split_once("### 3. Write the script").unwrap().0;
    assert!(before.contains("(breaking.md)"), "{before}");
    for name in ["writing.md", "engine.md"] {
        assert!(read(name).contains("(breaking.md)"), "{name}");
    }
    let page = read("breaking.md");
    for word in [
        "destruction = true",
        "pieces",
        "splinters",
        ":holds(",
        ":anchors(",
        "ka.rope(",
    ] {
        assert!(page.contains(word), "{word}");
    }
}

/// `ka validate` breaks nothing, and says less.
#[test]
fn the_scripts_of_the_skill_that_break_have_nothing_wrong() {
    let (project, _) = project();
    let asked = ["inspect", "hutch.kasset", "--pieces", "--json"];
    let output = run(project.path(), &asked);
    let found = document(&output);
    assert_eq!(output.status.code(), Some(0), "{found:#}");
    assert_eq!(found["destruction"], true, "the page turns it on");
    assert_eq!(found["findings"], json!([]), "{found:#}");
    let parts = found["parts"].as_array().unwrap();
    let count = |path: &str| {
        let part = parts.iter().find(|it| it["path"] == path);
        part.unwrap_or_else(|| panic!("{path}: {found:#}"))["pieces"]["count"].clone()
    };
    // Board by board, and the lid whole.
    assert_eq!(count("hutch/body"), 5);
    assert_eq!(count("hutch/lid"), json!(null));
    let fixings = found["fixings"].as_array().unwrap();
    assert_eq!(fixings.len(), 2);
    for fixing in fixings {
        // On the back, the third shape of the script, and a hair decides nothing.
        let end = &fixing["ends"][0];
        assert_eq!((&end["piece"], &end["beside"]), (&json!(2), &json!(null)));
    }
}

/// Those of the blocks one after the other, then those of the sentences.
#[test]
fn the_commands_of_the_skill_exist() {
    let (project, _) = project();
    let pictures = TempDir::new().unwrap();
    let pages = pages();
    let blocks = pages.iter().flat_map(|page| blocks(page, "sh"));
    let mut commands: Vec<&str> = blocks.flat_map(str::lines).collect();
    assert!(commands.len() > 10, "{commands:?}");

    let sentences = pages
        .iter()
        .flat_map(|page| page.split('`').skip(1).step_by(2));
    let said: BTreeSet<&str> = sentences.filter(|it| !it.contains('\n')).collect();
    let of_ka = said
        .iter()
        .filter(|it| it.starts_with("ka ") && !it.contains('<'));
    commands.extend(of_ka);

    for command in commands {
        // As a shell gives them: the numbers of a camera are between quotes, without a space.
        let written = command.replace("/tmp", pictures.path().to_str().unwrap());
        let written = written.replace('\'', "");
        let words: Vec<&str> = written.split_whitespace().collect();
        let mut args = words.strip_prefix(&["ka"]).expect(command).to_vec();
        match args[0] {
            // Named alone, it is the command that is spoken of.
            _ if args.len() == 1 && !["limits", "references", "api"].contains(&args[0]) => {
                args.push("--help");
            }
            "render" => args.extend(["--size", "64x64"]),
            _ => {}
        }
        let output = run(project.path(), &args);
        let error = text(&output.stderr);
        assert_eq!(output.status.code(), Some(0), "{command}: {error}");
    }

    let help = ["render", "place"].map(|it| text(&run(project.path(), &[it, "--help"]).stdout));
    let help = help.concat();
    let options = said.iter().filter(|it| it.starts_with("--"));
    for option in options.filter_map(|it| it.split_whitespace().next()) {
        assert!(
            help.contains(&format!("{option} ")) || help.contains(&format!("{option}\n")),
            "{option}"
        );
    }
}
