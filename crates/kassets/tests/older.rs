//! The files that a later version wrote, from the command line: each command that is given one says so,
//! and how to have the version that knows it.

#[allow(dead_code)]
mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

use kassets_core::Folder;
use kassets_core::changes::{Changes, Said, Settings, Target, Tint};
use kassets_core::trials::Trials;
use serde_json::json;
use tempfile::TempDir;

use common::{command, gltf, text};

struct Home {
    project: TempDir,
    home: TempDir,
}

impl Home {
    fn new() -> Self {
        let home = Self {
            project: TempDir::new().unwrap(),
            home: TempDir::new().unwrap(),
        };
        let model = gltf(json!([{"name": "thing", "mesh": 0}]), json!({}));
        home.put("kassets.toml", "");
        home.put("chair.gltf", &model);
        assert_eq!(home.run(&["new", "stool.kasset"]).status.code(), Some(0));
        home
    }

    fn put(&self, name: &str, text: &str) {
        let path = self.project.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn run(&self, args: &[&str]) -> Output {
        let binary = Path::new(env!("CARGO_BIN_EXE_kassets"));
        let mut command = command(binary, self.project.path(), &self.home);
        command.args(args).output().unwrap()
    }

    /// Something is tried on the chair. Gives the name of its file.
    fn try_on_chair(&self) -> String {
        let folder = Folder::open(self.project.path()).unwrap();
        let trials = Trials::beside(&self.home.path().join("kassets/state.toml"));
        let chair = folder.root().join("chair.gltf");
        let opened = trials.open(&folder, &chair).unwrap();
        let mut changes = Changes::default();
        let settings = Settings {
            tint: Some(Said::To(Tint([1, 2, 3]))),
            ..Settings::default()
        };
        changes.put(Target::Model, settings);
        opened.file.give(changes);
        opened.file.write().unwrap();
        let files = fs::read_dir(self.home.path().join("kassets/trials")).unwrap();
        let names = files.map(|entry| entry.unwrap().file_name().into_string().unwrap());
        let mut names = names.filter(|name| name.ends_with(".toml"));
        names.next().unwrap()
    }

    /// As a later Kassets writes it again.
    fn make_later(&self, name: &str) {
        let path = self.home.path().join("kassets").join(name);
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("version = 1\n"), "{text}");
        let text = text.replacen("version = 1\n", "version = 2\nlater = 3\n", 1);
        fs::write(path, text).unwrap();
    }

    /// All the files of the project and of the user.
    fn files(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut files = BTreeMap::new();
        let mut folders = vec![self.project.path().to_owned(), self.home.path().to_owned()];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else {
                    let bytes = fs::read(&path).unwrap();
                    files.insert(path, bytes);
                }
            }
        }
        files
    }
}

#[test]
fn a_command_on_a_file_of_a_later_version_says_to_update() {
    let home = Home::new();
    for (name, own) in [
        ("variants/blue", "name = \"Blue\"\nmodel = \"chair.gltf\"\n"),
        ("looks/silk", "name = \"Silk\"\n"),
        ("views/table", "name = \"Table\"\n"),
        ("references/shop", "name = \"Shop\"\n"),
        ("exports/stool", "file = \"stool.glb\"\n"),
    ] {
        let text = format!("version = 2\nlater = 3\n{own}");
        home.put(&format!("kassets/{name}.toml"), &text);
    }
    assert_eq!(home.run(&["trust"]).status.code(), Some(0));
    home.make_later("trusted.toml");
    let trial = home.try_on_chair();
    home.make_later(&format!("trials/{trial}"));

    let before = home.files();
    let render = ["render", "chair.gltf"];
    for (args, code, file) in [
        // Those that are asked for one.
        (
            &["variants", "rename", "blue.toml", "Red"][..],
            3,
            "blue.toml",
        ),
        (&["variants", "duplicate", "blue.toml"], 3, "blue.toml"),
        (&["variants", "delete", "blue.toml"], 3, "blue.toml"),
        (
            &[render[0], render[1], "--variant", "blue.toml"],
            3,
            "blue.toml",
        ),
        (&[render[0], render[1], "--trial"], 3, trial.as_str()),
        (&["looks", "rename", "silk.toml", "Wool"], 3, "silk.toml"),
        (&["looks", "delete", "silk.toml"], 3, "silk.toml"),
        (&["views", "rename", "table.toml", "Bar"], 3, "table.toml"),
        (&["views", "delete", "table.toml"], 3, "table.toml"),
        (
            &["references", "rename", "shop.toml", "Bar"],
            3,
            "shop.toml",
        ),
        (&["references", "delete", "shop.toml"], 3, "shop.toml"),
        (&["export", "stool.kasset"], 3, "stool.toml"),
        (&["trust"], 3, "trusted.toml"),
        (&["trust", "--remove"], 3, "trusted.toml"),
        // Those that list them: the rest is said.
        (&["variants"], 0, "blue.toml"),
        (&["inspect", "chair.gltf"], 0, "blue.toml"),
        (&["looks"], 0, "silk.toml"),
        (&["views"], 0, "table.toml"),
        (&["references"], 0, "shop.toml"),
        (&["export", "--all", "--check"], 3, "stool.toml"),
    ] {
        let output = home.run(args);
        let said = text(&output.stdout) + &text(&output.stderr);
        assert_eq!(output.status.code(), Some(code), "{args:?}: {said}");
        let line = said.lines().find(|line| line.contains(file));
        let line = line.unwrap_or_else(|| panic!("{args:?}: {said}"));
        let is_said = line.contains("version 2") && line.contains("`ka update`");
        assert!(is_said, "{args:?}: {line}");
        assert_eq!(home.files(), before, "{args:?}");
    }
}

/// The places given by hand are beside their script, and not under `kassets/`.
#[test]
fn places_of_a_later_version_are_left_and_said() {
    let home = Home::new();
    home.put(
        "yard.kasset",
        "\
local stool = require('./stool.kasset')
return ka.model({ version = 1, placed = './yard.placed.toml', make = function()
	return ka.part('yard', { stool:make() })
end })
",
    );
    let places = "version = 2\nlater = 3\n\n[[placed]]\nkey = \"yard/stool\"\nturn = 15\n";
    home.put("yard.placed.toml", places);
    let before = home.files();
    for args in [
        &["validate", "yard.kasset"][..],
        &["inspect", "yard.kasset"],
        &["place", "yard.kasset", "yard/stool", "--by", "1,0,0"],
        &["place", "yard.kasset", "yard/stool", "--as-script"],
    ] {
        let output = home.run(args);
        let said = text(&output.stdout) + &text(&output.stderr);
        assert_ne!(output.status.code(), Some(0), "{args:?}: {said}");
        let line = said.lines().find(|line| line.contains("yard.placed.toml"));
        let line = line.unwrap_or_else(|| panic!("{args:?}: {said}"));
        let is_said = line.contains("version 2") && line.contains("`ka update`");
        assert!(is_said, "{args:?}: {line}");
        assert_eq!(home.files(), before, "{args:?}");
    }
}
