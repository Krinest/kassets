//! `ka export --all --plan`, `ka export --all --engine` and `ka engine` through the real binary: what an
//! engine gets, why, and what settles a refusal.

#[allow(dead_code)]
mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::thread;
use std::time::{Duration, SystemTime};

use kassets_core::content::Number;
use serde_json::{Value, json};
use tempfile::TempDir;

use common::{command, document, text};

const BUILD: &str = "kassets/build";

/// A model that draws one box, and may be longer or higher.
fn part(name: &str, setting: &str, written: &str) -> String {
    format!(
        "local paint = ka.material('{name}', {{ tint = '#30383f' }})\n\
         return ka.model({{ version = 1,\n\
         \tsettings = {{ ka.length('{setting}', {written}, {{ min = 1, max = 20 }}) }},\n\
         \tmake = function(s)\n\
         \t\treturn ka.part('{name}', {{ ka.box(s.{setting}, 1, 1):paint(paint) }})\n\
         \tend,\n\
         }})\n"
    )
}

/// A model that only places these: the name it gives each, its script, and what `:make` is given.
fn placing(name: &str, placed: &[(&str, &str, &str)]) -> String {
    let mut script = String::new();
    for (at, (_, path, _)) in placed.iter().enumerate() {
        script.push_str(&format!("local m{at} = require(\"./{path}\")\n"));
    }
    script.push_str(&format!(
        "return ka.model({{ version = 1, make = function()\n\treturn ka.part('{name}', {{\n"
    ));
    for (at, (node, _, given)) in placed.iter().enumerate() {
        script.push_str(&format!(
            "\t\tm{at}:make({given}):move({}, 0, 0):named('{node}'),\n",
            at * 30
        ));
    }
    script + "\t})\nend })\n"
}

struct Workshop {
    project: TempDir,
    home: TempDir,
}

impl Workshop {
    /// A project whose scripts may run.
    fn with(files: &[(&str, &str)]) -> Self {
        let workshop = Self {
            project: TempDir::new().unwrap(),
            home: TempDir::new().unwrap(),
        };
        workshop.put("kassets.toml", "");
        for (name, content) in files {
            workshop.put(name, content);
        }
        ended(&workshop.run(&["trust"]), 0);
        workshop
    }

    fn at(&self, name: &str) -> PathBuf {
        self.project.path().join(name)
    }

    fn put(&self, name: &str, content: impl AsRef<[u8]>) {
        let path = self.at(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.at(name)).unwrap()
    }

    fn run_from(&self, folder: &str, args: &[&str]) -> Output {
        let binary = Path::new(env!("CARGO_BIN_EXE_kassets"));
        let output = command(binary, &self.at(folder), &self.home)
            // A movement that is noted in a moment is not worth keeping, but for a test.
            .env("KASSETS_TEST_KEEP_ALL", "1")
            .args(args)
            .output()
            .unwrap();
        println!("$ ka {}", args.join(" "));
        println!("{}{}", text(&output.stdout), text(&output.stderr));
        output
    }

    fn run(&self, args: &[&str]) -> Output {
        self.run_from("", args)
    }

    /// Runs a command that Kassets said, as it is typed in a shell.
    #[track_caller]
    fn types_from(&self, folder: &str, said: &str) {
        let rest = said.strip_prefix("ka ").expect(said);
        let line = format!("'{}' {rest}", env!("CARGO_BIN_EXE_kassets"));
        let shell = command(Path::new("/bin/sh"), &self.at(folder), &self.home)
            .args(["-c", &line])
            .output()
            .unwrap();
        println!("$ {said}");
        ended(&shell, 0);
    }

    #[track_caller]
    fn says(&self, model: &str, word: &str) {
        ended(&self.run(&["engine", "set", model, word]), 0);
    }

    #[track_caller]
    fn plan(&self, code: i32) -> Value {
        let output = self.run(&["export", "--all", "--plan", "--json"]);
        ended(&output, code);
        document(&output)
    }

    #[track_caller]
    fn builds(&self) -> Value {
        let output = self.run(&["export", "--all", "--engine", "--json"]);
        ended(&output, 0);
        document(&output)
    }

    /// All the files of the project, with what they hold and their dates.
    fn files(&self) -> BTreeMap<PathBuf, (Vec<u8>, SystemTime)> {
        let mut found = BTreeMap::new();
        let mut next = vec![self.project.path().to_owned()];
        while let Some(folder) = next.pop() {
            let date = fs::metadata(&folder).unwrap().modified().unwrap();
            for entry in fs::read_dir(&folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    next.push(path);
                } else {
                    let date = fs::metadata(&path).unwrap().modified().unwrap();
                    found.insert(path.clone(), (fs::read(&path).unwrap(), date));
                }
            }
            // A file that came and went leaves another date there.
            found.insert(folder, (Vec::new(), date));
        }
        found
    }
}

#[track_caller]
fn ended(output: &Output, code: i32) {
    let said = text(&output.stderr);
    let found = text(&output.stdout);
    assert_eq!(output.status.code(), Some(code), "{said}\n{found}");
}

/// This text of each thing of a list.
fn each<'a>(list: &'a Value, what: &str) -> Vec<&'a str> {
    let list = list.as_array().unwrap().iter();
    list.map(|it| it[what].as_str().unwrap()).collect()
}

#[track_caller]
fn of<'a>(list: &'a Value, id: &str) -> &'a Value {
    let found = list.as_array().unwrap().iter().find(|it| it["id"] == id);
    found.unwrap_or_else(|| panic!("no {id}: {list:#}"))
}

/// The command that a sentence says.
#[track_caller]
fn command_in(said: &str) -> String {
    let command = said.split('`').nth(1);
    command
        .unwrap_or_else(|| panic!("no command: {said}"))
        .to_owned()
}

#[test]
fn on_demand_is_made_when_something_places_it() {
    let yard = placing("yard", &[("lamp", "parts/lamp.kasset", "")]);
    let workshop = Workshop::with(&[
        ("yard.kasset", &yard),
        ("parts/lamp.kasset", &part("lamp", "high", "3")),
        ("parts/crate.kasset", &part("crate", "wide", "1")),
    ]);
    // Nobody asks for anything: nothing is made, and a build says how to ask.
    let plan = workshop.plan(0);
    assert_eq!(plan["outputs"], json!([]));
    let ids = ["parts/crate", "parts/lamp", "yard"];
    assert_eq!(each(&plan["left"], "id"), ids);
    let refused = workshop.run(&["export", "--all", "--engine"]);
    ended(&refused, 2);
    assert!(!workshop.at(BUILD).exists());
    let command = command_in(&text(&refused.stderr));
    assert_eq!(plan["settle"], json!(command));
    workshop.types_from("", &command);

    let built = workshop.builds();
    assert_eq!(each(&built["outputs"], "id"), ["parts/lamp", "yard"]);
    assert_eq!(each(&built["outputs"], "asked"), ["needed", "always"]);
    let left = workshop.plan(0);
    assert_eq!(each(&left["left"], "id"), ["parts/crate"]);
    assert_eq!(left["left"][0]["wanted"], "on_demand");
    // The same files as when the script is named.
    let index = workshop.read("kassets/build/index.json");
    let named = workshop.run(&["export", "yard.kasset", "--engine", "--json"]);
    assert_eq!(document(&named)["written"], json!([]));
    assert_eq!(workshop.read("kassets/build/index.json"), index);
}

#[test]
fn a_model_that_is_never_made_stops_what_needs_it() {
    // Names that a shell or an option would take for something else.
    let lamp = "-it's a lamp.kasset";
    let yard = placing(
        "yard",
        &[
            ("lamp", lamp, ""),
            ("red", "parts/crate.kasset", "{}, { variant = '-dark red' }"),
        ],
    );
    let red = "version = 1\nname = \"Dark red\"\nmodel = \"parts/crate.kasset\"\n\n\
               [[change]]\non = \"model\"\ntint = \"#aa0000\"\n";
    let workshop = Workshop::with(&[
        ("yard.kasset", &yard),
        (lamp, &part("lamp", "high", "3")),
        ("parts/crate.kasset", &part("crate", "wide", "1")),
        ("kassets/variants/-dark red.toml", red),
        (
            "hut.kasset",
            &placing("hut", &[("crate", "parts/crate.kasset", "")]),
        ),
    ]);
    workshop.says("yard.kasset", "always");
    // It is never made, and only a model that is not made places it: it stops nothing.
    workshop.says("parts/crate.kasset", "never");
    let plan = workshop.plan(0);
    assert_eq!(plan["stopped"], json!([]));
    assert_eq!(of(&plan["left"], "parts/crate")["wanted"], "never");

    workshop.says("./-it's a lamp.kasset", "never");
    let variant = "--variant=-dark red.toml";
    let set = workshop.run(&["engine", "set", "parts/crate.kasset", "never", variant]);
    ended(&set, 0);
    let before = workshop.files();
    let refused = workshop.run(&["export", "--all", "--engine"]);
    ended(&refused, 1);
    let said = text(&refused.stderr);
    assert!(said.contains("is never made, and yard needs it"), "{said}");
    assert_eq!(workshop.files(), before);

    // Each command that is said settles its own, from any folder.
    let stopped = workshop.plan(1)["stopped"].clone();
    assert_eq!(each(&stopped, "source"), [lamp, "parts/crate.kasset"]);
    assert_eq!(stopped[0]["needed_by"][0]["source"], "yard.kasset");
    let command = stopped[0]["settle"].as_str().unwrap();
    assert!(said.contains(command), "{said}");
    workshop.types_from("", command);
    assert_eq!(workshop.plan(1)["stopped"].as_array().unwrap().len(), 1);
    let output = workshop.run_from("parts", &["export", "--all", "--plan"]);
    ended(&output, 1);
    workshop.types_from("parts", &command_in(&text(&output.stdout)));
    let plan = workshop.plan(0);
    assert_eq!(plan["stopped"], json!([]));
    assert_eq!(plan["outputs"].as_array().unwrap().len(), 3);
    assert_eq!(workshop.read("kassets/variants/-dark red.toml"), red);
}

#[test]
fn the_plan_says_why_each_output_is_there() {
    let yard = placing(
        "yard",
        &[
            ("lamp", "parts/lamp.kasset", ""),
            ("gate", "gate.kasset", "{ wide = 4 }"),
        ],
    );
    let gate = "\
local lamp = require('./parts/lamp.kasset')
return ka.model({ version = 1,
	settings = { ka.length('wide', 3, { min = 1, max = 20 }) },
	make = function(s)
		return ka.part('gate', { ka.box(s.wide, 1, 1), lamp:make():named('lamp') })
	end,
})
";
    let workshop = Workshop::with(&[
        ("yard.kasset", &yard),
        ("gate.kasset", gate),
        ("parts/lamp.kasset", &part("lamp", "high", "3")),
    ]);
    workshop.says("yard.kasset", "always");
    let outputs = workshop.plan(0)["outputs"].clone();
    let lamp = of(&outputs, "parts/lamp");
    assert_eq!(lamp["asked"], "needed");
    assert_eq!(lamp["placed_by"], json!(["gate 4.00 m", "yard"]));
    assert_eq!(lamp["needed_by"], json!(["gate#wide=4", "yard"]));
    let yard = of(&outputs, "yard");
    let said = (&yard["asked"], &yard["wanted"], &yard["placed_by"]);
    assert_eq!(said, (&json!("always"), &json!("always"), &json!([])));

    // One that is asked for by itself is always there, whatever places it. Its word is for its script as it
    // is written: with other settings, it is there because it is placed.
    workshop.says("gate.kasset", "always");
    let outputs = workshop.plan(0)["outputs"].clone();
    assert_eq!(of(&outputs, "gate")["asked"], "always");
    let placed = of(&outputs, "gate#wide=4");
    assert_eq!(placed["asked"], "needed");
    assert_eq!(placed["wanted"], "always");
    let text = text(&workshop.run(&["export", "--all", "--plan"]).stdout);
    assert!(
        text.contains("placed by gate, gate 4.00 m and yard"),
        "{text}"
    );
}

#[test]
fn the_plan_writes_nothing() {
    let workshop = Workshop::with(&[
        (
            "yard.kasset",
            &placing("yard", &[("lamp", "parts/lamp.kasset", "")]),
        ),
        ("parts/lamp.kasset", &part("lamp", "high", "3")),
    ]);
    workshop.says("yard.kasset", "always");
    let plans = |code: i32| {
        let before = workshop.files();
        workshop.plan(code);
        ended(&workshop.run(&["export", "--all", "--plan"]), code);
        assert!(workshop.files() == before);
    };
    plans(0);
    assert!(!workshop.at(BUILD).exists());
    workshop.builds();
    plans(0);
    workshop.put("parts/lamp.kasset", part("lamp", "high", "4"));
    plans(0);
    workshop.says("parts/lamp.kasset", "never");
    plans(1);
}

#[test]
fn a_build_that_says_nothing_is_no_error_of_a_plan() {
    let workshop = Workshop::with(&[
        (
            "yard.kasset",
            &placing("yard", &[("lamp", "parts/lamp.kasset", "")]),
        ),
        ("parts/lamp.kasset", &part("lamp", "high", "3")),
    ]);
    workshop.says("yard.kasset", "always");
    let states = || {
        let plan = workshop.plan(0);
        assert_eq!(plan["shared"], json!([]));
        each(&plan["outputs"], "state")
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    assert_eq!(states(), ["new", "new"]);
    workshop.builds();
    assert_eq!(states(), ["same", "same"]);
    assert_eq!(workshop.plan(0)["is_same"], true);

    let index: Value = serde_json::from_str(&workshop.read("kassets/build/index.json")).unwrap();
    let with = |field: &str, value: Value| {
        let mut index = index.clone();
        index[field] = value;
        workshop.put("kassets/build/index.json", index.to_string());
    };
    // Its files may be half those of another one.
    with("unfinished", json!(true));
    assert_eq!(states(), ["changed", "changed"]);
    with("version", json!(99));
    assert_eq!(states(), ["new", "new"]);
    workshop.put("kassets/build/index.json", "{");
    assert_eq!(states(), ["new", "new"]);
}

#[test]
fn two_that_part_and_two_that_become_one_are_said() {
    let lamp = "parts/lamp.kasset";
    let workshop = Workshop::with(&[
        ("yard.kasset", &placing("yard", &[("lamp", lamp, "")])),
        ("depot.kasset", &placing("depot", &[("lamp", lamp, "")])),
        (lamp, &part("lamp", "high", "3")),
        ("parts/crate.kasset", &part("crate", "wide", "1")),
    ]);
    workshop.says("yard.kasset", "always");
    workshop.says("depot.kasset", "always");
    workshop.builds();
    assert_eq!(workshop.plan(0)["shared"], json!([]));

    workshop.put(
        "depot.kasset",
        placing("depot", &[("lamp", lamp, "{ high = 4 }")]),
    );
    let parted = json!([{
        "before": ["parts/lamp"],
        "now": ["parts/lamp", "parts/lamp#high=4"],
        "who": [["depot", "parts/lamp#high=4"], ["yard", "parts/lamp"]],
    }]);
    assert_eq!(workshop.plan(0)["shared"], parted);
    workshop.builds();
    assert_eq!(workshop.plan(0)["shared"], json!([]));

    workshop.put("depot.kasset", placing("depot", &[("lamp", lamp, "")]));
    let joined = json!([{
        "before": ["parts/lamp", "parts/lamp#high=4"],
        "now": ["parts/lamp"],
        "who": [["depot", "parts/lamp"], ["yard", "parts/lamp"]],
    }]);
    assert_eq!(workshop.plan(0)["shared"], joined);
    workshop.builds();

    // Another model in the place of the lamp is no lamp that parts.
    let crate_there = placing("depot", &[("lamp", "parts/crate.kasset", "")]);
    workshop.put("depot.kasset", crate_there);
    assert_eq!(workshop.plan(0)["shared"], json!([]));
}

#[test]
fn what_nobody_asks_for_any_more_is_said() {
    let workshop = Workshop::with(&[
        (
            "yard.kasset",
            &placing("yard", &[("lamp", "parts/lamp.kasset", "")]),
        ),
        (
            "hut.kasset",
            &placing("hut", &[("crate", "parts/crate.kasset", "")]),
        ),
        ("parts/lamp.kasset", &part("lamp", "high", "3")),
        ("parts/crate.kasset", &part("crate", "wide", "1")),
    ]);
    workshop.says("yard.kasset", "always");
    workshop.says("hut.kasset", "always");
    workshop.builds();
    assert_eq!(workshop.plan(0)["gone"], json!([]));
    workshop.says("hut.kasset", "on-demand");
    let plan = workshop.plan(0);
    assert_eq!(plan["gone"], json!(["parts/crate", "hut"]));
    assert_eq!(plan["is_same"], false);
    assert_eq!(each(&plan["left"], "id"), ["hut", "parts/crate"]);
    let said = text(&workshop.run(&["export", "--all", "--plan"]).stdout);
    assert!(said.contains("2 not asked for any more"), "{said}");
    let built = workshop.builds();
    let removed = built["removed"].as_array().unwrap();
    assert!(removed.contains(&json!("outputs/hut.json")), "{removed:?}");
    assert_eq!(workshop.plan(0)["gone"], json!([]));
}

#[test]
fn the_plan_in_json_says_what_the_text_says() {
    let (lamp, slab, crated) = (
        "parts/lamp.kasset",
        "parts/slab.kasset",
        "parts/crate.kasset",
    );
    let slab_in_oak = |tint: &str| part("slab", "long", "5").replace("#30383f", tint);
    let yard = |long: &str| {
        placing(
            "yard",
            &[
                ("lamp", lamp, ""),
                ("slab", slab, long),
                ("post", "parts/post.kasset", ""),
            ],
        )
    };
    let depot = |high: &str| {
        placing(
            "depot",
            &[
                ("lamp", lamp, high),
                ("slab", slab, "{ long = 6 }"),
                ("crate", crated, ""),
            ],
        )
    };
    let workshop = Workshop::with(&[
        ("yard.kasset", &yard("{ long = 8 }")),
        ("depot.kasset", &depot("")),
        ("kiosk.kasset", &part("kiosk", "wide", "2")),
        ("bridge.kasset", &part("bridge", "long", "9")),
        ("bench.kasset", &part("bench", "long", "2")),
        (lamp, &part("lamp", "high", "3")),
        (slab, &slab_in_oak("#806040")),
        (crated, &part("crate", "wide", "1")),
        ("parts/post.kasset", &part("post", "high", "2")),
    ]);
    for model in ["yard.kasset", "depot.kasset", "kiosk.kasset"] {
        workshop.says(model, "always");
    }
    workshop.builds();
    // The lamp parts, the two slabs become one, the crate stops all, the kiosk is asked for no more, and the
    // slab has another colour.
    workshop.put("yard.kasset", yard("{ long = 6 }"));
    workshop.put("depot.kasset", depot("{ high = 4 }"));
    workshop.put(slab, slab_in_oak("#406080"));
    workshop.says("kiosk.kasset", "on-demand");
    workshop.says("bridge.kasset", "never");
    workshop.says(crated, "never");

    let plan = workshop.plan(1);
    let output = workshop.run(&["export", "--all", "--plan"]);
    ended(&output, 1);
    let said = text(&output.stdout);

    // Every case is there.
    let state = |id: &str| of(&plan["outputs"], id)["state"].as_str().unwrap();
    assert_eq!(state("parts/lamp#high=4"), "new");
    assert_eq!(state("yard"), "changed");
    assert_eq!(state("parts/lamp"), "same");
    assert_eq!(of(&plan["left"], "bench")["wanted"], "on_demand");
    assert_eq!(of(&plan["left"], "bridge")["wanted"], "never");
    assert_eq!(each(&plan["stopped"], "id"), ["parts/crate"]);
    assert_eq!(plan["shared"].as_array().unwrap().len(), 2);
    assert_eq!(plan["gone"], json!(["kiosk", "parts/slab#long=8"]));
    assert_eq!(plan["worn"], json!(["slab"]));

    // The rows of the text, from the JSON alone.
    let texts = |list: &Value| -> Vec<String> {
        let list = list.as_array().unwrap().iter();
        list.map(|it| it.as_str().unwrap().to_owned()).collect()
    };
    let row = |cells: [&str; 4]| cells.map(str::to_owned).to_vec();
    let mut rows: Vec<Vec<String>> = Vec::new();
    for (state, word) in [("new", "new"), ("changed", "changed"), ("same", "the same")] {
        let outputs = plan["outputs"].as_array().unwrap().iter();
        for it in outputs.filter(|it| it["state"] == state) {
            let why = match it["asked"].as_str().unwrap() {
                "always" => "always".to_owned(),
                _ => format!("placed by {}", texts(&it["placed_by"]).join(" and ")),
            };
            let [id, name] = ["id", "name"].map(|key| it[key].as_str().unwrap());
            rows.push(row([word, id, name, &why]));
        }
    }
    for id in texts(&plan["gone"]) {
        rows.push(vec!["not asked for".to_owned(), id]);
    }
    for it in plan["left"].as_array().unwrap() {
        let why = match it["wanted"].as_str().unwrap() {
            "never" => "never",
            _ => "on demand, and nothing places it",
        };
        let [id, name] = ["id", "name"].map(|key| it[key].as_str().unwrap());
        rows.push(row(["not made", id, name, why]));
    }
    let (table, notes) = said.split_once("\n\n").unwrap();
    let found: Vec<Vec<String>> = table
        .lines()
        .map(|line| {
            let cells = line.split("  ").map(str::trim);
            cells
                .filter(|it| !it.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .collect();
    assert_eq!(found, rows);

    // What is said under them.
    let mut wanted = Vec::new();
    for shared in plan["shared"].as_array().unwrap() {
        let [before, now] = ["before", "now"].map(|key| texts(&shared[key]));
        let is = match before.len() {
            1 => format!("{} is now {}", before[0], now.join(" and ")),
            _ => format!("{} are now one, {}", before.join(" and "), now[0]),
        };
        let who = shared["who"].as_array().unwrap().iter();
        let who = who.map(|it| format!("{} gets {}", texts(it)[0], texts(it)[1]));
        wanted.push(format!("{is}: {}.", who.collect::<Vec<_>>().join(", ")));
    }
    wanted.push(format!(": {}", texts(&plan["worn"]).join(", ")));
    let stopped = &plan["stopped"][0];
    wanted.push(format!(
        "stopped: {} is never made, and {} needs it: nothing is written. `{}`",
        stopped["id"].as_str().unwrap(),
        stopped["needed_by"][0]["id"].as_str().unwrap(),
        stopped["settle"].as_str().unwrap()
    ));
    let counts = &plan["counts"];
    wanted.push(format!(
        "{}: {} new, {} changed, {} the same, {} not asked for any more",
        plan["folder"].as_str().unwrap(),
        counts["new"],
        counts["changed"],
        counts["same"],
        counts["gone"]
    ));
    for what in wanted {
        assert!(notes.contains(&what), "{what}\n{notes}");
    }
}

#[test]
fn a_variant_that_is_always_made_is_the_one_that_a_script_places() {
    let red = "version = 1\nname = 'Red' # mine\nmodel = \"parts/lamp.kasset\"\n\n\
               [[change]]\non = \"model\"\ntint = \"#aa0000\"\n";
    let yard = placing(
        "yard",
        &[("lamp", "parts/lamp.kasset", "{}, { variant = 'red' }")],
    );
    let workshop = Workshop::with(&[
        ("yard.kasset", &yard),
        ("parts/lamp.kasset", &part("lamp", "high", "3")),
        ("kassets/variants/red.toml", red),
    ]);
    workshop.says("yard.kasset", "always");
    workshop.builds();
    let placed = workshop.read("kassets/build/index.json");
    let placed: Value = serde_json::from_str(&placed).unwrap();
    let placed = of(&placed["outputs"], "parts/lamp~red")["content"].clone();

    workshop.says("yard.kasset", "on-demand");
    let set = ["engine", "set", "parts/lamp.kasset"];
    let set = |word: &str| {
        let args = [&set[..], &[word, "--variant", "Red", "--json"]].concat();
        let output = workshop.run(&args);
        ended(&output, 0);
        document(&output)
    };
    let said = set("always");
    assert_eq!(said["action"], "written");
    assert_eq!(said["file"], "kassets/variants/red.toml");
    assert_eq!(set("always")["action"], "unchanged");
    let model = "model = \"parts/lamp.kasset\"\n";
    let wanted = red.replace(model, &format!("{model}engine = \"always\"\n"));
    assert_eq!(workshop.read("kassets/variants/red.toml"), wanted);
    workshop.builds();
    let alone: Value = serde_json::from_str(&workshop.read("kassets/build/index.json")).unwrap();
    assert_eq!(each(&alone["outputs"], "id"), ["parts/lamp~red"]);
    assert_eq!(alone["outputs"][0]["content"], placed);

    set("on-demand");
    assert_eq!(workshop.read("kassets/variants/red.toml"), red);
}

#[test]
fn what_an_engine_gets_is_written_by_a_command_and_touches_nothing_else() {
    let workshop = Workshop::with(&[
        ("parts/lamp.kasset", &part("lamp", "high", "3")),
        (
            "kassets.toml",
            "# ours\n[engine] # mine\nto = \"made/engine\"\n",
        ),
        ("bench.glb", ""),
    ]);
    let before = workshop.read("kassets.toml");
    workshop.says("parts/lamp.kasset", "always");
    let lines = "\n[engine.models]\n\"parts/lamp.kasset\" = \"always\"\n";
    assert_eq!(workshop.read("kassets.toml"), format!("{before}{lines}"));
    workshop.builds();
    assert!(workshop.at("made/engine/index.json").is_file());
    // From the folder of the model too.
    let output = workshop.run_from("parts", &["engine", "set", "lamp.kasset", "on-demand"]);
    ended(&output, 0);
    assert_eq!(workshop.read("kassets.toml"), before);

    // A file is made with what places it: it may only be refused.
    ended(&workshop.run(&["engine", "set", "bench.glb", "always"]), 2);
    workshop.says("bench.glb", "never");
    assert_eq!(workshop.plan(0)["left"][0]["id"], "bench.glb");
    ended(&workshop.run(&["engine", "set", "lamp.kasset", "never"]), 3);
}

#[test]
fn what_cannot_be_made_is_said_and_nothing_is_written() {
    let workshop = Workshop::with(&[
        (
            "yard.kasset",
            &placing("yard", &[("lamp", "parts/lamp.kasset", "")]),
        ),
        ("parts/lamp.kasset", &part("lamp", "high", "3")),
    ]);
    workshop.says("yard.kasset", "always");
    workshop.builds();
    let refused = |code: i32| {
        let before = workshop.files();
        let output = workshop.run(&["export", "--all", "--plan", "--json"]);
        ended(&output, code);
        ended(&workshop.run(&["export", "--all", "--engine"]), code);
        assert!(workshop.files() == before);
        document(&output)["error"].clone()
    };
    let yard = workshop.read("yard.kasset");
    workshop.put("yard.kasset", "error('no yard')");
    let error = refused(1);
    assert_eq!(error["kind"], "script_failed");
    assert_eq!(error["file"], "yard.kasset");

    // One that is asked for and is gone would leave the engine without a word.
    fs::remove_file(workshop.at("yard.kasset")).unwrap();
    let error = refused(2);
    assert_eq!(error["file"], "yard.kasset");
    workshop.types_from("", &command_in(error["message"].as_str().unwrap()));
    assert_eq!(workshop.plan(0)["outputs"], json!([]));

    workshop.put("yard.kasset", yard);
    workshop.says("yard.kasset", "always");
    ended(&workshop.run(&["trust", "--remove"]), 0);
    assert_eq!(refused(1)["kind"], "not_trusted");
    ended(&workshop.run(&["export", "--all", "--plan", "--trust"]), 0);
}

#[test]
fn a_word_taken_back_from_a_folder_leaves_where_the_project_is() {
    let lamp = part("lamp", "high", "3");
    let workshop = Workshop::with(&[("parts/lamp.kasset", &lamp)]);
    let project = || {
        let output = workshop.run_from("parts", &["export", "--all", "--plan", "--json"]);
        ended(&output, 0);
        document(&output)["project"].clone()
    };
    let set = |folder: &str, model: &str, word: &str| {
        let output = workshop.run_from(folder, &["engine", "set", model, word, "--json"]);
        ended(&output, 0);
        document(&output)
    };
    // Nothing else than the file says that the parts are in a project.
    let before = project();
    set("parts", "lamp.kasset", "always");
    let said = set("parts", "lamp.kasset", "on-demand");
    assert_eq!(said["action"], "written");
    assert_eq!(workshop.read("kassets.toml"), "");
    assert_eq!(project(), before);
    let said = set("parts", "lamp.kasset", "on-demand");
    assert_eq!(said["action"], "unchanged");

    // From its root, the file is of no use once it is empty: it goes, and that is what is said.
    let model = "parts/lamp.kasset";
    set("", model, "always");
    let said = set("", model, "on-demand");
    assert_eq!(said["action"], "removed");
    assert_eq!(said["file"], "kassets.toml");
    assert!(!workshop.at("kassets.toml").exists());
    workshop.says(model, "always");
    let output = workshop.run(&["engine", "set", model, "on-demand"]);
    let said = text(&output.stdout);
    assert!(said.contains("\nremoved: kassets.toml"), "{said}");
}

#[test]
fn with_no_model_asked_for_the_plan_takes_nothing_from_the_build() {
    let workshop = Workshop::with(&[
        (
            "yard.kasset",
            &placing("yard", &[("lamp", "parts/lamp.kasset", "")]),
        ),
        ("parts/lamp.kasset", &part("lamp", "high", "3")),
    ]);
    workshop.says("yard.kasset", "always");
    workshop.builds();
    workshop.says("yard.kasset", "on-demand");
    let plan = workshop.plan(0);
    assert_eq!(plan["gone"], json!([]));
    assert_eq!(plan["counts"]["gone"], 0);
    assert_eq!(plan["is_to_write"], false);
    let said = text(&workshop.run(&["export", "--all", "--plan"]).stdout);
    assert!(
        said.contains("no model is asked for: nothing is written"),
        "{said}"
    );
    assert!(
        said.ends_with("kassets/build: nothing is written\n"),
        "{said}"
    );
    assert!(!said.contains("leaves the build"), "{said}");
    // It is so: the build of before stays.
    let before = workshop.files();
    ended(&workshop.run(&["export", "--all", "--engine"]), 2);
    assert!(workshop.files() == before);
}

#[test]
fn a_folder_that_the_build_refuses_is_refused_by_the_plan() {
    let workshop = Workshop::with(&[
        (
            "yard.kasset",
            &placing("yard", &[("lamp", "parts/lamp.kasset", "")]),
        ),
        ("parts/lamp.kasset", &part("lamp", "high", "3")),
        ("kassets/build/mine.txt", "mine"),
    ]);
    workshop.says("yard.kasset", "always");
    let refused = |code: i32| {
        let before = workshop.files();
        let [planned, built] = ["--plan", "--engine"].map(|what| {
            let output = workshop.run(&["export", "--all", what, "--json"]);
            ended(&output, code);
            document(&output)["error"].clone()
        });
        assert_eq!(planned, built);
        assert!(workshop.files() == before);
        planned["message"].as_str().unwrap().to_owned()
    };
    let said = refused(2);
    assert!(said.contains("holds no build of Kassets"), "{said}");
    fs::remove_file(workshop.at("kassets/build/mine.txt")).unwrap();
    workshop.builds();

    // A link in it, for one file then for a folder.
    let link = |name: &str| {
        let path = workshop.at(BUILD).join(name);
        let away = workshop.at("away");
        fs::rename(&path, &away).unwrap();
        std::os::unix::fs::symlink(&away, &path).unwrap();
        let said = refused(3);
        assert!(said.contains("is a link"), "{said}");
        fs::remove_file(&path).unwrap();
        fs::rename(&away, &path).unwrap();
    };
    link("outputs/yard.json");
    link("outputs");
    assert_eq!(workshop.plan(0)["is_same"], true);
}

#[test]
fn two_models_that_one_script_holds_do_not_part() {
    // The left and the right of a yard, which have both a bar.
    let yard = |bar: &str| {
        format!(
            "\
local post = ka.model({{ version = 1,
	settings = {{ ka.length('high', 2, {{ min = 1, max = 20 }}) }},
	make = function(s) return ka.part('post', {{ ka.box(1, s.high, 1) }}) end,
}})
local rail = ka.model({{ version = 1, make = function()
	return ka.part('rail', {{ ka.box(3, 1, 1) }})
end }})
local left = ka.model({{ version = 1, make = function()
	return ka.part('left', {{ post:make():named('bar') }})
end }})
local right = ka.model({{ version = 1, make = function()
	return ka.part('right', {{ {bar}:named('bar') }})
end }})
return ka.model({{ version = 1, make = function()
	return ka.part('yard', {{ left:make(), right:make():move(9, 0, 0) }})
end }})
"
        )
    };
    let workshop = Workshop::with(&[("yard.kasset", &yard("post:make()"))]);
    workshop.says("yard.kasset", "always");
    workshop.builds();
    workshop.put("yard.kasset", yard("rail:make()"));
    let plan = workshop.plan(0);
    assert_eq!(of(&plan["outputs"], "yard:rail")["state"], "new");
    assert_eq!(plan["shared"], json!([]));

    // The same model with another setting does part.
    workshop.put("yard.kasset", yard("post:make({ high = 3 })"));
    let parted = json!([{
        "before": ["yard:post"],
        "now": ["yard:post", "yard:post#high=3"],
        "who": [["yard:left", "yard:post"], ["yard:right", "yard:post#high=3"]],
    }]);
    assert_eq!(workshop.plan(0)["shared"], parted);
}

#[test]
fn a_model_in_the_place_of_another_one_of_its_script_does_not_part() {
    // A script and the helper that has its name: both models have the path `yard`, and the second its part.
    let helper = "\
local M = {}
M.post = ka.model({ version = 1, make = function()
	return ka.part('post', { ka.box(1, 2, 1) })
end })
return M
";
    let red = "version = 1\nname = \"Red\"\nmodel = \"yard.kasset\"\n\n\
               [[change]]\non = \"model\"\ntint = \"#aa0000\"\n";
    let whole = |name: &str, given: &str| placing(name, &[("bar", "yard.kasset", given)]);
    let post = |name: &str| {
        let placed = placing(name, &[("bar", "yard", "")]);
        placed.replace("require(\"./yard\")", "require(\"./yard\").post")
    };
    let workshop = Workshop::with(&[
        ("yard.kasset", &part("yard", "long", "4")),
        ("yard.luau", helper),
        ("kassets/variants/red.toml", red),
        ("gate.kasset", &post("gate")),
        ("hut.kasset", &post("hut")),
    ]);
    workshop.says("gate.kasset", "always");
    workshop.says("hut.kasset", "always");
    workshop.builds();

    // The post stays in the hut, and the gate has the model of the script in its place.
    workshop.put("gate.kasset", whole("gate", ""));
    let plan = workshop.plan(0);
    assert_eq!(of(&plan["outputs"], "yard")["state"], "new");
    assert_eq!(of(&plan["outputs"], "yard:post")["state"], "same");
    assert_eq!(plan["shared"], json!([]));

    // The other way round.
    workshop.put("hut.kasset", whole("hut", ""));
    workshop.builds();
    workshop.put("gate.kasset", post("gate"));
    let plan = workshop.plan(0);
    assert_eq!(of(&plan["outputs"], "yard:post")["state"], "new");
    assert_eq!(plan["shared"], json!([]));

    // The same model with another look does part.
    workshop.put("gate.kasset", whole("gate", "{}, { variant = 'red' }"));
    let parted = json!([{
        "before": ["yard"],
        "now": ["yard", "yard~red"],
        "who": [["gate", "yard~red"], ["hut", "yard"]],
    }]);
    assert_eq!(workshop.plan(0)["shared"], parted);
}

/// A yard that places a lamp and a crate that wears a picture, with its build.
fn a_built_yard() -> Workshop {
    let crated = "\
local oak = ka.material('oak', { texture = { color = './oak.png' }, pattern = 0.5 })
return ka.model({ version = 1, make = function()
	return ka.part('crate', { ka.box(1, 1, 1):paint(oak) })
end })
";
    let yard = placing(
        "yard",
        &[
            ("lamp", "parts/lamp.kasset", ""),
            ("crate", "parts/crate.kasset", ""),
        ],
    );
    let workshop = Workshop::with(&[
        ("yard.kasset", &yard),
        ("parts/lamp.kasset", &part("lamp", "high", "3")),
        ("parts/crate.kasset", crated),
    ]);
    let mut oak = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(4, 4, image::Rgb([150, 100, 50]))
        .write_to(&mut oak, image::ImageFormat::Png)
        .unwrap();
    workshop.put("parts/oak.png", oak.into_inner());
    workshop.says("yard.kasset", "always");
    workshop.builds();
    assert_eq!(workshop.plan(0)["is_same"], true);
    workshop
}

/// The plan says that these files are written again, and these outputs alone with them. The build writes
/// them as they were, and `written` in all.
#[track_caller]
fn is_written_again(workshop: &Workshop, damaged: &[&str], outputs: &[&str], written: &[&str]) {
    let plan = workshop.plan(0);
    assert_eq!(plan["damaged"], json!(damaged));
    let states = plan["outputs"].as_array().unwrap().iter();
    let changed = states.filter(|it| it["state"] != "same");
    let changed: Vec<&str> = changed.map(|it| it["id"].as_str().unwrap()).collect();
    assert_eq!(changed, outputs);
    assert_eq!(plan["is_same"], false);
    assert_eq!(plan["is_to_write"], true);
    let said = text(&workshop.run(&["export", "--all", "--plan"]).stdout);
    let why = format!(
        "missing from the build, or of another size: {}\n",
        damaged.join(", ")
    );
    assert!(said.contains(&why), "{said}");
    assert!(!said.contains("only what the index says"), "{said}");
    assert_eq!(workshop.builds()["written"], json!(written));
    let plan = workshop.plan(0);
    assert_eq!(plan["damaged"], json!([]));
    assert_eq!(plan["is_same"], true);
}

#[test]
fn a_file_that_is_missing_from_the_build_is_written_again() {
    let workshop = a_built_yard();
    let file = |name: &str| workshop.at(BUILD).join(name);
    let model = "models/parts.lamp.fbx";
    let before = fs::read(file(model)).unwrap();
    fs::remove_file(file(model)).unwrap();
    is_written_again(&workshop, &[model], &["parts/lamp"], &[model, "index.json"]);
    assert!(fs::read(file(model)).unwrap() == before);

    let described = "outputs/yard.json";
    fs::remove_file(file(described)).unwrap();
    is_written_again(
        &workshop,
        &[described],
        &["yard"],
        &[described, "index.json"],
    );
}

#[test]
fn a_file_of_the_build_that_has_another_size_is_written_again() {
    let workshop = a_built_yard();
    let model = "models/parts.lamp.fbx";
    let path = workshop.at(BUILD).join(model);
    let before = fs::read(&path).unwrap();
    fs::write(&path, &before[..before.len() / 2]).unwrap();
    is_written_again(&workshop, &[model], &["parts/lamp"], &[model, "index.json"]);
    assert!(fs::read(&path).unwrap() == before);
}

#[test]
fn a_file_of_no_output_that_is_missing_from_the_build_is_written_again() {
    let workshop = a_built_yard();
    // The crate that wears the picture holds nothing of it: it is the same.
    let picture = "pictures/parts.oak.png";
    fs::remove_file(workshop.at(BUILD).join(picture)).unwrap();
    is_written_again(&workshop, &[picture], &[], &[picture, "index.json"]);
    let ignored = ".gitignore";
    fs::remove_file(workshop.at(BUILD).join(ignored)).unwrap();
    is_written_again(&workshop, &[ignored], &[], &[ignored]);
}

#[test]
fn a_path_that_is_written_in_another_form_is_refused_with_the_right_one() {
    let workshop = Workshop::with(&[("lamp.kasset", &part("lamp", "high", "3"))]);
    for (line, right) in [
        (
            "\"./lamp.kasset\" = \"never\"",
            "is to be written \"lamp.kasset\"",
        ),
        ("\"../x.kasset\" = \"always\"", "from its root"),
    ] {
        let rules = format!("[engine.models]\n{line}\n");
        workshop.put("kassets.toml", &rules);
        for args in [
            &["export", "--all", "--plan"][..],
            &["export", "--all", "--engine"],
            &["engine", "set", "lamp.kasset", "on-demand"],
        ] {
            let output = workshop.run(args);
            ended(&output, 3);
            let said = text(&output.stderr);
            assert!(said.contains("line 2") && said.contains(right), "{said}");
        }
        assert_eq!(workshop.read("kassets.toml"), rules);
    }
}

#[test]
fn what_only_a_stopped_model_places_says_so_and_stops_at_once_when_it_is_never_made() {
    let lamp = "parts/lamp.kasset";
    let workshop = Workshop::with(&[
        (
            "yard.kasset",
            &placing("yard", &[("gate", "gate.kasset", "")]),
        ),
        ("gate.kasset", &placing("gate", &[("lamp", lamp, "")])),
        (lamp, &part("lamp", "high", "3")),
        ("parts/crate.kasset", &part("crate", "wide", "1")),
    ]);
    workshop.says("yard.kasset", "always");
    workshop.says("gate.kasset", "never");
    let plan = workshop.plan(1);
    assert_eq!(each(&plan["stopped"], "id"), ["gate"]);
    let held = of(&plan["left"], "parts/lamp");
    assert_eq!(held["wanted"], "on_demand");
    let gate = json!([{ "id": "gate", "name": "gate", "source": "gate.kasset" }]);
    assert_eq!(held["needed_by"], gate);
    assert_eq!(of(&plan["left"], "parts/crate")["needed_by"], json!([]));
    let said = text(&workshop.run(&["export", "--all", "--plan"]).stdout);
    for why in [
        "on demand, and only what is stopped places it: gate\n",
        "on demand, and nothing places it\n",
    ] {
        assert!(said.contains(why), "{said}");
    }

    // Both are said, each with its command: there is no second stop after the first one.
    workshop.says(lamp, "never");
    let stopped = workshop.plan(1)["stopped"].clone();
    assert_eq!(each(&stopped, "id"), ["parts/lamp", "gate"]);
    assert_eq!(stopped[0]["needed_by"], gate);
    let refused = workshop.run(&["export", "--all", "--engine"]);
    ended(&refused, 1);
    let said = text(&refused.stderr);
    for command in each(&stopped, "settle") {
        assert!(said.contains(command), "{said}");
        workshop.types_from("", command);
    }
    let ids = ["parts/lamp", "gate", "yard"];
    assert_eq!(each(&workshop.plan(0)["outputs"], "id"), ids);
}

#[test]
fn a_plan_is_the_same_only_when_the_index_is() {
    let lamp = "parts/lamp.kasset";
    let workshop = Workshop::with(&[
        ("yard.kasset", &placing("yard", &[("lamp", lamp, "")])),
        (lamp, &part("lamp", "high", "3")),
    ]);
    // There is no build, and none is asked for.
    let plan = workshop.plan(0);
    assert_eq!(plan["is_same"], false);
    assert_eq!(plan["is_to_write"], false);

    workshop.says("yard.kasset", "always");
    workshop.builds();
    assert_eq!(workshop.plan(0)["is_same"], true);
    // The lamp is there already: what changes is why, which the index says.
    workshop.says(lamp, "always");
    let plan = workshop.plan(0);
    assert_eq!(each(&plan["outputs"], "state"), ["same", "same"]);
    assert_eq!(plan["is_same"], false);
    assert_eq!(plan["is_to_write"], true);
    let said = text(&workshop.run(&["export", "--all", "--plan"]).stdout);
    assert!(said.contains("only what the index says"), "{said}");
    assert_eq!(workshop.builds()["written"], json!(["index.json"]));
    let plan = workshop.plan(0);
    assert_eq!(plan["is_same"], true);
    assert_eq!(plan["is_to_write"], false);
}

#[test]
fn the_command_of_a_refusal_takes_back_a_script_that_is_named_wrong() {
    // It gives a model, and only its name says that it is a helper.
    let lamp = part("lamp", "high", "3");
    let rules = "[engine.models]\n\"lamp.luau\" = \"always\"\n";
    let workshop = Workshop::with(&[("lamp.luau", &lamp), ("kassets.toml", rules)]);
    let refused = workshop.run(&["export", "--all", "--plan"]);
    ended(&refused, 2);
    workshop.types_from("", &command_in(&text(&refused.stderr)));
    assert_eq!(workshop.plan(0)["outputs"], json!([]));
    // No other word is said of it.
    let set = workshop.run(&["engine", "set", "lamp.luau", "never"]);
    ended(&set, 2);
    let said = text(&set.stderr);
    assert!(said.contains("rename it to lamp.kasset"), "{said}");
}

#[test]
fn what_is_not_right_in_a_model_is_said_once_for_its_variants() {
    let crate_ = "\
local red = ka.material('red', { tint = '#aa3322' })
local grey = ka.material('grey', { tint = '#888888' })
return ka.model({ version = 1, make = function()
	return ka.part('crate', { ka.box(1, 1, 1):paint(red), ka.box(1, 1, 1):move(0.5, 0, 0):paint(grey) })
end })
";
    let dark = "version = 1\nname = \"Dark\"\nmodel = \"crate.kasset\"\nengine = \"always\"\n\n\
                [[change]]\non = \"model\"\ntint = \"#222222\"\n";
    let workshop = Workshop::with(&[
        ("crate.kasset", crate_),
        ("kassets/variants/dark.toml", dark),
    ]);
    workshop.says("crate.kasset", "always");
    for args in [["--plan"], ["--engine"]] {
        let output = workshop.run(&[&["export", "--all"], &args[..]].concat());
        ended(&output, 0);
        let said = text(&output.stderr);
        let mut lines: Vec<&str> = said.lines().filter(|it| it.contains("flicker")).collect();
        assert!(!lines.is_empty(), "{said}");
        let all = lines.len();
        lines.sort_unstable();
        lines.dedup();
        assert_eq!(lines.len(), all, "{said}");
    }
    assert_eq!(workshop.plan(0)["outputs"].as_array().unwrap().len(), 2);
}

#[test]
fn a_change_that_has_no_effect_is_said_once_for_its_variant() {
    let old = "version = 1\nname = \"Old\"\nmodel = \"parts/lamp.kasset\"\nengine = \"always\"\n\n\
               [[change]]\non = { object = \"lamp_old\" }\ntint = \"#222222\"\n";
    let placed = [("lamp", "parts/lamp.kasset", "{}, { variant = 'old' }")];
    let workshop = Workshop::with(&[
        ("parts/lamp.kasset", &part("lamp", "high", "3")),
        ("gate.kasset", &placing("gate", &placed)),
        ("yard.kasset", &placing("yard", &placed)),
        ("kassets/variants/old.toml", old),
    ]);
    // An export of the variant says it.
    let export = ["export", "parts/lamp.kasset", "--variant", "Old"];
    let output = workshop.run(&export);
    ended(&output, 0);
    let said = text(&output.stderr);
    let gone = said.lines().find_map(|it| Some(&it[it.find("gone: ")?..]));
    let gone = gone.unwrap_or_else(|| panic!("{said}"));
    assert!(gone.starts_with("gone: object `lamp_old`"), "{gone}");
    let what = format!("the variant old.toml of parts/lamp.kasset: {gone}");

    // So does a build that is asked for the variant, and for two scripts that place it.
    workshop.says("gate.kasset", "always");
    workshop.says("yard.kasset", "always");
    assert_eq!(workshop.plan(0)["lost"], json!([what]));
    let built = workshop.builds();
    assert_eq!(built["lost"], json!([what]));
    assert_eq!(built["outputs"].as_array().unwrap().len(), 3);
    for args in [&["--all"][..], &["gate.kasset", "yard.kasset"]] {
        let output = workshop.run(&[&["export"], args, &["--engine"]].concat());
        ended(&output, 0);
        let said = text(&output.stderr);
        let line = format!("warning: {what}");
        assert_eq!(said.lines().filter(|it| *it == line).count(), 1, "{said}");
    }

    // A change of a part that is there is not said.
    workshop.put("kassets/variants/old.toml", old.replace("lamp_old", "lamp"));
    assert_eq!(workshop.builds()["lost"], json!([]));
}

#[test]
fn the_command_that_is_offered_is_of_what_places_others() {
    // The gate is first by its name, and places the lamp: the yard places it in its turn.
    let workshop = Workshop::with(&[
        (
            "gate.kasset",
            &placing("gate", &[("lamp", "parts/lamp.kasset", "")]),
        ),
        ("parts/crate.kasset", &part("crate", "wide", "1")),
        ("parts/lamp.kasset", &part("lamp", "high", "3")),
        (
            "yard.kasset",
            &placing(
                "yard",
                &[
                    ("gate", "gate.kasset", ""),
                    ("crate", "parts/crate.kasset", ""),
                ],
            ),
        ),
    ]);
    let command = workshop.plan(0)["settle"].as_str().unwrap().to_owned();
    assert!(command.ends_with(" yard.kasset always"), "{command}");
    let refused = workshop.run(&["export", "--all", "--engine"]);
    ended(&refused, 2);
    assert_eq!(command_in(&text(&refused.stderr)), command);
    workshop.types_from("", &command);
    let outputs = workshop.plan(0)["outputs"].clone();
    assert_eq!(outputs.as_array().unwrap().len(), 4);
    assert_eq!(of(&outputs, "yard")["asked"], "always");

    // When none places another, the first is offered.
    let workshop = Workshop::with(&[
        ("b.kasset", &part("b", "wide", "1")),
        ("a.kasset", &part("a", "wide", "1")),
    ]);
    let command = workshop.plan(0)["settle"].as_str().unwrap().to_owned();
    assert!(command.ends_with(" a.kasset always"), "{command}");
}

#[test]
fn each_refusal_of_a_build_has_its_line() {
    let workshop = Workshop::with(&[
        (
            "yard.kasset",
            &placing(
                "yard",
                &[
                    ("lamp", "parts/lamp.kasset", ""),
                    ("crate", "parts/crate.kasset", ""),
                ],
            ),
        ),
        ("parts/lamp.kasset", &part("lamp", "high", "3")),
        ("parts/crate.kasset", &part("crate", "wide", "1")),
    ]);
    workshop.says("yard.kasset", "always");
    workshop.says("parts/lamp.kasset", "never");
    workshop.says("parts/crate.kasset", "never");
    let stopped = workshop.plan(1)["stopped"].clone();
    let commands = each(&stopped, "settle");
    assert_eq!(commands.len(), 2);

    let refused = workshop.run(&["export", "--all", "--engine"]);
    ended(&refused, 1);
    let said = text(&refused.stderr);
    let lines: Vec<&str> = said
        .lines()
        .filter(|it| it.starts_with("error: "))
        .collect();
    assert_eq!(lines.len(), 2, "{said}");
    for (line, command) in lines.iter().zip(&commands) {
        assert!(
            line.contains("is never made") && line.contains(command),
            "{said}"
        );
    }
    // In JSON, the message is one text, a refusal on each of its lines.
    let refused = workshop.run(&["export", "--all", "--engine", "--json"]);
    ended(&refused, 1);
    let message = document(&refused)["error"]["message"].clone();
    let message = message.as_str().unwrap();
    assert_eq!(message.lines().count(), 2, "{message}");
    for (line, command) in message.lines().zip(&commands) {
        assert!(line.contains(command), "{message}");
    }
}

#[test]
fn a_foreign_folder_is_refused_before_a_script_runs() {
    let workshop = Workshop::with(&[
        ("yard.kasset", "error('the script ran')"),
        ("kassets/build/mine.txt", "mine"),
    ]);
    workshop.says("yard.kasset", "always");
    let before = workshop.files();
    for args in [
        &["export", "--all", "--engine"][..],
        &["export", "--all", "--plan"],
        &["export", "yard.kasset", "--engine"],
    ] {
        let refused = workshop.run(args);
        ended(&refused, 2);
        let said = text(&refused.stderr);
        assert!(said.contains("holds no build of Kassets"), "{said}");
        assert!(!said.contains("the script ran"), "{said}");
    }
    assert!(workshop.files() == before);
}

/// A door on a hinge: its movement is noted by a command, and taken by the next one.
const DOOR: &str = "\
return ka.model({
	version = 1,
	settings = { ka.angle('open', 30, { min = 0, max = 90 }) },
	motions = { ka.motion('open', 'open', 0, 90, { seconds = 2 }) },
	make = function(s)
		local door = ka.part('door', { ka.box(0.8, 2, 0.04):move(0.4, 1, 0) }):turn('y', -s.open)
		return ka.part('frame', { ka.part('post', { ka.box(0.1, 2.2, 0.1) }), door:move(0.1, 0, 0) })
	end,
})
";

/// A wall of stone, `long` metres long: large enough for its pieces to be kept.
fn stone_wall(long: &str) -> String {
    format!(
        "local stone = ka.matter('stone', {{ pieces = 0.2 }})\n\
         return ka.model({{ version = 1, make = function()\n\
         \treturn ka.part('site', {{ ka.part('wall', {{ ka.box({long}, 2, 0.2) }}) }}, {{ matter = stone }})\n\
         end }})\n"
    )
}

#[test]
fn a_part_broken_in_a_moment_is_not_said_to_be_broken_again() {
    let rules = "[modules]\ndestruction = true\n\n[engine.models]\n\"place.kasset\" = \"always\"\n";
    // A wall, whose pieces are kept, and a post, broken in a moment, whose pieces never are.
    let place = "local stone = ka.matter('stone', { pieces = 0.2 })\n\
                 return ka.model({ version = 1, make = function()\n\
                 \treturn ka.part('place', {\n\
                 \t\tka.part('wall', { ka.box(3, 2, 0.2) }),\n\
                 \t\tka.part('post', { ka.box(0.3, 0.6, 0.3) }):move(2, 0, 0),\n\
                 \t}, { matter = stone })\n\
                 end })\n";
    let workshop = Workshop::with(&[("kassets.toml", rules), ("place.kasset", place)]);
    // Its parts broken and kept.
    let ran = || {
        let plan = workshop.plan(0);
        let outputs = plan["outputs"].as_array().unwrap();
        let place = outputs.iter().find(|it| it["id"] == "place").unwrap();
        ["broken", "pieces_kept"].map(|key| place["ran"][key].as_u64().unwrap())
    };
    assert_eq!(ran(), [1, 0]);
    // The wall is taken; the post is broken again, as at each build.
    let said = text(&workshop.run(&["export", "--all", "--plan"]).stdout);
    assert!(said.contains("pieces kept: place\n"), "{said}");
    assert!(!said.contains("pieces broken"), "{said}");
    assert_eq!(ran(), [0, 1]);
}

#[test]
fn the_plan_says_what_ran() {
    let rules = "[modules]\ndestruction = true\n\n[engine.models]\n\
                 \"door.kasset\" = \"always\"\n\"wall.kasset\" = \"always\"\n";
    let wall = stone_wall("3");
    let workshop = Workshop::with(&[
        ("kassets.toml", rules),
        ("door.kasset", DOOR),
        ("wall.kasset", &wall),
    ]);
    // A file written just before a command may have been read either way: its movement is not kept.
    let settled = || thread::sleep(Duration::from_millis(100));
    settled();
    // For each output: its movements noted and kept, its parts broken and kept.
    let ran = || {
        let plan = workshop.plan(0);
        let outputs = plan["outputs"].as_array().unwrap().iter();
        let ran = outputs.map(|it| {
            let keys = ["noted", "movements_kept", "broken", "pieces_kept"];
            let counts = keys.map(|key| it["ran"][key].as_u64().unwrap());
            (it["id"].as_str().unwrap().to_owned(), counts)
        });
        ran.collect::<BTreeMap<String, [u64; 4]>>()
    };
    let wanted = |door: [u64; 4], wall: [u64; 4]| {
        BTreeMap::from([("door".to_owned(), door), ("wall".to_owned(), wall)])
    };
    assert_eq!(ran(), wanted([1, 0, 0, 0], [0, 0, 1, 0]));

    let said = text(&workshop.run(&["export", "--all", "--plan"]).stdout);
    for line in ["movements kept: door\n", "pieces kept: wall\n"] {
        assert!(said.contains(line), "{line}{said}");
    }
    for word in ["movements noted", "pieces broken"] {
        assert!(!said.contains(word), "{word}: {said}");
    }
    assert_eq!(ran(), wanted([0, 1, 0, 0], [0, 0, 0, 1]));

    // Its script runs all the same: a wall that changed is broken again, and the door keeps its movement.
    workshop.put("wall.kasset", stone_wall("4"));
    settled();
    assert_eq!(ran(), wanted([0, 1, 0, 0], [0, 0, 1, 0]));
    let said = text(&workshop.run(&["export", "--all", "--plan"]).stdout);
    assert!(said.contains("pieces kept: wall\n"), "{said}");
}

#[test]
fn an_output_changed_by_what_rests_in_it_alone_is_said_so() {
    // Two courses of a wall, the one on the other.
    let wall = "\
local concrete = ka.matter('concrete', { pieces = 0.2 })
return ka.model({ version = 1, make = function()
	return ka.part('wall', {
		ka.part('course_0', { ka.box(1, 0.25, 0.25) }, { matter = concrete }):move(0, 0.125, 0),
		ka.part('course_1', { ka.box(1, 0.25, 0.25) }, { matter = concrete }):move(0, 0.375, 0),
	})
end })
";
    let workshop = Workshop::with(&[("wall.kasset", wall)]);
    workshop.put("kassets.toml", "[modules]\ndestruction = true\n");
    workshop.says("wall.kasset", "always");
    workshop.builds();
    // As a build of a version that did not say what rests left it.
    let index_file = format!("{BUILD}/index.json");
    let mut index: Value = serde_json::from_str(&workshop.read(&index_file)).unwrap();
    let outputs = index["outputs"].as_array_mut().unwrap();
    let output = outputs.iter_mut().find(|it| it["id"] == "wall").unwrap();
    let file = format!("{BUILD}/{}", output["file"].as_str().unwrap());
    let mut described: Value = serde_json::from_str(&workshop.read(&file)).unwrap();
    let rests = described.as_object_mut().unwrap().remove("rests");
    assert!(rests.is_some(), "{described:#}");
    let bytes = serde_json::to_vec_pretty(&described).unwrap();
    let mut number = Number::default();
    number.add(&bytes);
    let model = file
        .replace("/outputs/", "/models/")
        .replace(".json", ".fbx");
    number.add(&fs::read(workshop.at(&model)).unwrap_or_default());
    output["content"] = json!(number.digits());
    workshop.put(&file, &bytes);
    workshop.put(&index_file, serde_json::to_vec_pretty(&index).unwrap());

    let plan = workshop.plan(0);
    assert_eq!(of(&plan["outputs"], "wall")["state"], "changed", "{plan:#}");
    assert_eq!(plan["rests_alone"], json!(["wall"]), "{plan:#}");
    let said = text(&workshop.run(&["export", "--all", "--plan"]).stdout);
    assert!(
        said.contains("\nonly what rests in them changed: wall\n"),
        "{said}"
    );
    // Once built again, it is the same.
    workshop.builds();
    assert_eq!(workshop.plan(0)["rests_alone"], json!([]));
}
