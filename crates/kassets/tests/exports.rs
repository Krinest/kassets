//! `ka export` through the real binary: the files it writes, their records, and what is out of date.

// The models written by hand are of no use here: a script makes them.
#[allow(dead_code)]
mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::time::{Duration, SystemTime};

use kassets_core::Folder;
use kassets_core::changes::{Changes, Choices, Given, Said, Settings, Target, Tint};
use kassets_core::unsaved::{Text, Unsaved, number_of};
use kassets_core::variants::Variants;
use serde_json::{Value, json};
use tempfile::TempDir;

use common::{command, demo, document, text};

const STOOL: &str = "\
local feet = require('./feet.kasset')
local wood = ka.material('wood', { texture = { color = 'textures/oak.png' } })

return ka.model({
	version = 1,
	settings = { ka.length('width', 0.4, { min = 0.3, max = 0.6 }) },
	make = function(s)
		return ka.part('stool', {
			ka.part('seat', { ka.box(s.width, 0.04, 0.3):paint(wood) }),
			feet:make({}),
		})
	end,
})
";

const FEET: &str = "\
local iron = ka.material('iron', { tint = '#444444', metallic = 1 })

return ka.model({ version = 1, make = function()
	return ka.part('feet', { ka.box(0.1, 0.4, 0.1):paint(iron) })
end })
";

/// A stool that asks for a script above its folder.
const HIGH_STOOL: &str = "\
local feet = require('../parts/feet.kasset')

return ka.model({ version = 1, make = function()
	return ka.part('stool', { feet:make({}) })
end })
";

const FILE: &str = "furniture/stool.glb";

/// A project with a stool, and a home that lasts where it may be trusted.
struct Workshop {
    project: TempDir,
    home: TempDir,
}

impl Workshop {
    fn new() -> Self {
        let workshop = Self::bare();
        workshop.put("kassets.toml", "");
        workshop
    }

    /// One where Kassets keeps nothing yet.
    fn bare() -> Self {
        let workshop = Self {
            project: TempDir::new().unwrap(),
            home: TempDir::new().unwrap(),
        };
        workshop.put("furniture/stool.kasset", STOOL);
        workshop.put("furniture/feet.kasset", FEET);
        workshop.put("furniture/textures/oak.png", picture([150, 100, 50]));
        workshop
    }

    /// One whose stool is exported, and whose scripts may run.
    fn exported() -> Self {
        let workshop = Self::new();
        ended(&workshop.run(&["export", "furniture/stool.kasset"]), 0);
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

    fn run(&self, args: &[&str]) -> Output {
        self.run_from("", args)
    }

    fn run_from(&self, folder: &str, args: &[&str]) -> Output {
        let binary = Path::new(env!("CARGO_BIN_EXE_kassets"));
        let output = command(binary, &self.at(folder), &self.home)
            .args(args)
            .output()
            .unwrap();
        println!("$ ka {}", args.join(" "));
        println!("{}{}", text(&output.stdout), text(&output.stderr));
        output
    }

    /// The real path of one of its folders, as the commands say it.
    fn real(&self, folder: &str) -> String {
        let real = fs::canonicalize(self.at(folder)).unwrap();
        real.to_str().unwrap().to_owned()
    }

    /// Exports the stool from a folder, and gives the project it went to and the file.
    #[track_caller]
    fn exports_from(&self, folder: &str, args: &[&str]) -> (String, String) {
        let output = self.run_from(folder, &[&["export", "--json"][..], args].concat());
        ended(&output, 0);
        let said = document(&output);
        let word = |key: &str| said[key].as_str().unwrap().to_owned();
        assert!(said["record"].is_string(), "{said}");
        (word("project"), word("file"))
    }

    /// The folder that `ka trust` names from one of the project.
    #[track_caller]
    fn trusts_from(&self, folder: &str) -> String {
        let output = self.run_from(folder, &["trust", "--json"]);
        ended(&output, 0);
        let said = document(&output);
        assert_eq!(said["projects"].as_array().unwrap().len(), 1);
        said["projects"][0].as_str().unwrap().to_owned()
    }

    /// What `--all` says of the only export, `--check` or not.
    #[track_caller]
    fn all(&self, more: &[&str], code: i32) -> Value {
        let mut args = vec!["export", "--all", "--json"];
        args.extend(more);
        let output = self.run(&args);
        ended(&output, code);
        let mut said = document(&output);
        assert_eq!(said["exports"].as_array().unwrap().len(), 1);
        said["exports"][0].take()
    }

    #[track_caller]
    fn assert_state(&self, state: &str, code: i32) {
        let before = self.files();
        assert_eq!(self.all(&["--check"], code)["state"], state);
        assert_eq!(self.files(), before, "nothing is written");
    }

    /// All the files, by their paths, with what they hold.
    fn files(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut found = BTreeMap::new();
        let mut next = vec![self.project.path().to_owned()];
        while let Some(folder) = next.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    next.push(path);
                } else {
                    let bytes = fs::read(&path).unwrap();
                    found.insert(path, bytes);
                }
            }
        }
        found
    }

    /// The record of a file, by its path, and its text.
    #[track_caller]
    fn record(&self, file: &str) -> (String, String) {
        let says = format!("file = \"{file}\"\n");
        let records = fs::read_dir(self.at("kassets/exports")).unwrap();
        let mut found = records.filter_map(|record| {
            let record = record.unwrap();
            let text = fs::read_to_string(record.path()).unwrap();
            let name = record.file_name().into_string().unwrap();
            let is_it = text.contains(&says);
            is_it.then(|| (format!("kassets/exports/{name}"), text))
        });
        let one = found.next().expect("it has a record");
        assert!(found.next().is_none());
        one
    }

    fn keep(&self, name: &str, changes: &Changes) {
        let (variants, stool) = self.variants();
        variants.keep(&stool, name, changes).unwrap();
    }

    fn variants(&self) -> (Variants, PathBuf) {
        let folder = Folder::open(self.project.path()).unwrap();
        let stool = folder.root().join("furniture/stool.kasset");
        (Variants::of(&folder).unwrap(), stool)
    }

    /// The width of the model of a file, as `inspect` says it.
    fn width(&self, file: &str) -> f64 {
        let output = self.run(&["inspect", file, "--json"]);
        ended(&output, 0);
        document(&output)["size_m"]["width"].as_f64().unwrap()
    }
}

fn picture(colour: [u8; 3]) -> Vec<u8> {
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(4, 4, image::Rgb(colour))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    png.into_inner()
}

/// Blue, and of this width.
fn blue(width: f64) -> Changes {
    let mut choices = Choices::default();
    choices.put("width", Some(Given::Number(width)), &[]);
    let mut changes = Changes::default();
    changes.put_choices(choices);
    let tint = Settings {
        tint: Some(Said::To(Tint([0, 0, 220]))),
        ..Settings::default()
    };
    changes.put(Target::Object("stool/seat".into()), tint);
    changes
}

#[track_caller]
fn ended(output: &Output, code: i32) {
    let said = text(&output.stderr);
    let found = text(&output.stdout);
    assert_eq!(output.status.code(), Some(code), "{said}\n{found}");
}

#[test]
fn an_export_has_its_record() {
    let workshop = Workshop::new();
    let output = workshop.run(&["export", "furniture/stool.kasset"]);
    ended(&output, 0);
    assert_eq!(text(&output.stderr), "");
    let (path, record) = workshop.record(FILE);
    let said = format!("{FILE}: written, {path} says it\n");
    assert_eq!(text(&output.stdout), said);
    println!("{record}");
    for line in [
        "version = 1\n",
        "file = \"furniture/stool.glb\"\n",
        "script = \"furniture/stool.kasset\"\n",
        "detail = \"fine\"\n",
        "\n  \"furniture/feet.kasset\",\n  \"furniture/stool.kasset\",\n  \
         \"furniture/textures/oak.png\",\n",
    ] {
        assert!(record.contains(line), "{line}");
    }
    assert!(!record.contains("variant") && !record.contains("[settings]"));
    assert_eq!(workshop.width(FILE), 0.4);
    let before = workshop.files();
    let again = workshop.run(&["export", "furniture/stool.kasset", "--json"]);
    ended(&again, 0);
    assert_eq!(document(&again)["written"], false);
    assert_eq!(workshop.files(), before);

    // With a variant and settings, elsewhere in the project.
    workshop.keep("Meeting room", &blue(0.5));
    let args = ["export", "furniture/stool.kasset", "--variant"];
    let output = workshop.run(&[&args[..], &["Meeting room", "--json"]].concat());
    ended(&output, 0);
    assert_eq!(text(&output.stderr), "");
    let said = document(&output);
    let file = "furniture/stool-meeting-room.glb";
    assert_eq!(said["file"], file);
    assert_eq!(said["variant"]["name"], "Meeting room");
    assert_eq!(said["written"], true);
    assert_eq!(workshop.width(file), 0.5);
    // Its changes are in the file: the picture under the tint is another one.
    let glb = |file| fs::read(workshop.at(file)).unwrap();
    let oak = glb("furniture/textures/oak.png");
    let holds = |file| glb(file).windows(oak.len()).any(|it| it == oak);
    assert!(holds(FILE) && !holds(file));
    fs::create_dir(workshop.at("out")).unwrap();
    let more = [
        "Meeting room",
        "--set",
        "width=0.6",
        "--detail",
        "light",
        "--to",
        "out/wide.glb",
    ];
    let output = workshop.run(&[&args[..], &more].concat());
    ended(&output, 0);
    assert_eq!(workshop.width("out/wide.glb"), 0.6);
    let (_, record) = workshop.record("out/wide.glb");
    println!("{record}");
    assert!(record.contains("detail = \"light\"") && record.ends_with("[settings]\nwidth = 0.6\n"));
}

#[test]
fn an_inspection_of_a_variant_is_the_one_that_is_exported() {
    let workshop = Workshop::new();
    let inspect = |args: &[&str]| {
        let output = workshop.run(&[&["inspect", "--json"][..], args].concat());
        ended(&output, 0);
        document(&output)
    };
    let without_feet = |mut changes: Changes| {
        let hidden = Settings {
            hidden: true,
            ..Settings::default()
        };
        changes.put(Target::Object("stool/feet".into()), hidden);
        changes
    };
    // It gives a setting, puts a tint on a part and hides another one.
    workshop.keep("Meeting room", &without_feet(blue(0.5)));
    let asked = ["furniture/stool.kasset", "--variant", "Meeting room"];
    let found = inspect(&asked);
    ended(&workshop.run(&[&["export"][..], &asked].concat()), 0);
    let exported = inspect(&["furniture/stool-meeting-room.glb"]);
    for key in ["size_m", "triangles", "materials"] {
        assert_eq!(found[key], exported[key], "{key}");
    }
    // But for what each part came from, which a file does not say.
    let parts = |found: &Value| {
        let mut parts = found["parts"].as_array().unwrap().clone();
        for part in &mut parts {
            part["source"] = Value::Null;
        }
        parts
    };
    assert_eq!(parts(&found), parts(&exported));
    assert_eq!(found["size_m"]["width"], 0.5);
    assert_eq!(found["triangles"], 12);
    // The picture under the tint is another one, that the file holds.
    assert_eq!(found["textures"].as_array().unwrap().len(), 1);
    assert_eq!(found["textures"][0]["source"], "embedded");

    assert_eq!(found["settings"][0]["value"], 0.5);
    assert_eq!(found["variant"]["name"], "Meeting room");
    assert_eq!(found["variant"]["file"], found["variants"][0]["file"]);
    // What is hidden is not gone.
    assert_eq!(found["variants"][0]["lost"], json!([]));
    let output = workshop.run(&[&["inspect"][..], &asked].concat());
    ended(&output, 0);
    let report = text(&output.stdout);
    assert!(report.contains("\nvariant    Meeting room ("), "{report}");

    // What is typed comes over it.
    let wide = inspect(&[&asked[..], &["--set", "width=0.6"]].concat());
    assert_eq!(wide["size_m"]["width"], 0.6);
    assert_eq!(wide["triangles"], 12);

    // A file has its variants too.
    ended(&workshop.run(&["export", "furniture/stool.kasset"]), 0);
    let (variants, stool) = workshop.variants();
    let glb = stool.with_extension("glb");
    let changes = without_feet(Changes::default());
    variants.keep(&glb, "Seat alone", &changes).unwrap();
    assert_eq!(inspect(&[FILE])["triangles"], 24);
    let alone = inspect(&[FILE, "--variant", "Seat alone"]);
    assert_eq!(alone["triangles"], 12);
    assert_eq!(alone["variant"]["name"], "Seat alone");
    assert_eq!(
        (&alone["settings"], &alone["detail"]),
        (&json!(null), &json!(null))
    );
}

#[test]
fn a_changed_script_makes_its_exports_out_of_date() {
    for changed in ["furniture/stool.kasset", "furniture/feet.kasset"] {
        let workshop = Workshop::exported();
        workshop.assert_state("up_to_date", 0);
        let script = fs::read_to_string(workshop.at(changed)).unwrap();
        workshop.put(changed, format!("{script}-- a word\n"));
        workshop.assert_state("out_of_date", 1);
        workshop.put(changed, script);
        workshop.assert_state("up_to_date", 0);
    }
}

#[test]
fn a_changed_texture_or_variant_too() {
    let workshop = Workshop::exported();
    workshop.put("furniture/textures/oak.png", picture([1, 2, 3]));
    workshop.assert_state("out_of_date", 1);

    let workshop = Workshop::new();
    workshop.keep("Blue", &blue(0.5));
    let args = ["export", "furniture/stool.kasset", "--variant", "Blue"];
    ended(&workshop.run(&args), 0);
    workshop.assert_state("up_to_date", 0);
    let (variants, stool) = workshop.variants();
    let summary = variants.of_model(&stool).unwrap().variants.remove(0);
    let kept = variants.open(&summary.file).unwrap();
    let kept = variants.keep_over(&kept, &blue(0.55)).unwrap();
    workshop.assert_state("out_of_date", 1);
    variants.delete(&kept).unwrap();
    // It is not out of date: nobody can make it again.
    workshop.assert_state("unknown", 3);
}

/// The variant of the feet that `ROOM` places.
fn feet(colour: &str) -> String {
    format!(
        "version = 1\nname = \"Feet\"\nmodel = \"furniture/feet.kasset\"\n\n\
         [[change]]\non = \"model\"\ntint = \"{colour}\"\n"
    )
}

/// A script that places a variant of another one, once it is exported.
fn placed() -> Workshop {
    let workshop = Workshop::new();
    let room = "\
local feet = require('./feet.kasset')
return ka.model({ version = 1, make = function()
	return ka.part('room', { feet:make({}, { variant = 'feet-1a2b' }) })
end })
";
    workshop.put("furniture/room.kasset", room);
    workshop.put("kassets/variants/feet-1a2b.toml", feet("#aa0000"));
    ended(&workshop.run(&["export", "furniture/room.kasset"]), 0);
    ended(&workshop.run(&["trust"]), 0);
    workshop
}

#[test]
fn an_export_is_late_when_its_variant_changes() {
    let workshop = placed();
    let file = "kassets/variants/feet-1a2b.toml";
    workshop.assert_state("up_to_date", 0);
    workshop.put(file, feet("#0000aa"));
    workshop.assert_state("out_of_date", 1);
    workshop.put(file, feet("#aa0000"));
    workshop.assert_state("up_to_date", 0);
    // Its name is not in the file that is written.
    workshop.put(file, feet("#aa0000").replace("\"Feet\"", "\"Red feet\""));
    workshop.assert_state("up_to_date", 0);
    // Nor are its zones, which are not put on.
    let zone = "\n[[change]]\non = { object = \"feet\", zone = \"Front\" }\n\
        steps = [{ region = [0.0, 0.1, 0.1], reach = 0.3 }]\ntint = \"#0000aa\"\n";
    workshop.put(file, feet("#aa0000") + zone);
    workshop.assert_state("up_to_date", 0);
    fs::remove_file(workshop.at(file)).unwrap();
    workshop.assert_state("out_of_date", 1);
}

#[test]
fn a_variant_that_is_placed_is_said_and_written() {
    let workshop = placed();
    let (_, record) = workshop.record("furniture/room.glb");
    assert!(
        record.contains("\"kassets/variants/feet-1a2b.toml\""),
        "{record}"
    );
    let inspect = |file: &str| {
        let output = workshop.run(&["inspect", file, "--json"]);
        ended(&output, 0);
        document(&output)
    };
    let script = inspect("furniture/room.kasset");
    let variants = script["sources"].as_array().unwrap().iter();
    let variants: Vec<&Value> = variants.map(|it| &it["variant"]).collect();
    assert_eq!(variants, [&Value::Null, &json!("feet-1a2b")]);
    let output = workshop.run(&["inspect", "furniture/room.kasset"]);
    assert!(text(&output.stdout).contains("variant feet-1a2b"));
    // Both have the colour of the variant, and not the one of the script.
    let written = inspect("furniture/room.glb");
    let plain = {
        workshop.put("kassets/variants/feet-1a2b.toml", feet("#444444"));
        ended(&workshop.run(&["export", "--all"]), 0);
        inspect("furniture/room.glb")
    };
    assert_ne!(written["materials"], plain["materials"]);
}

/// A room that places a file of the furniture.
fn room_of(file: &str) -> String {
    format!(
        "local bench = ka.file('./{file}')
return ka.model({{ version = 1, make = function()
\treturn ka.part('room', {{ bench:make():named('bench_door') }})
end }})
"
    )
}

#[test]
fn an_export_of_a_script_is_refused() {
    let workshop = Workshop::exported();
    workshop.put("furniture/room.kasset", room_of("stool.glb"));
    let output = workshop.run(&["inspect", "furniture/room.kasset"]);
    assert_ne!(output.status.code(), Some(0));
    let what = "furniture/stool.glb is an export of furniture/stool.kasset: ask for it with require(\"./stool.kasset\")";
    assert!(
        text(&output.stderr).contains(what),
        "{}",
        text(&output.stderr)
    );
}

#[test]
fn an_export_is_late_when_its_placed_file_changes() {
    let workshop = Workshop::new();
    let bench = |name: &str| fs::read(demo().join(name)).unwrap();
    workshop.put("furniture/bench.glb", bench("chair_simple.glb"));
    workshop.put("furniture/room.kasset", room_of("bench.glb"));
    ended(&workshop.run(&["export", "furniture/room.kasset"]), 0);
    ended(&workshop.run(&["trust"]), 0);
    let (_, record) = workshop.record("furniture/room.glb");
    assert!(record.contains("\"furniture/bench.glb\""), "{record}");
    let output = workshop.run(&["inspect", "furniture/room.kasset", "--json"]);
    ended(&output, 0);
    let sources = document(&output)["sources"].clone();
    let files: Vec<&Value> = sources
        .as_array()
        .unwrap()
        .iter()
        .map(|it| &it["file"])
        .collect();
    assert_eq!(files, [&Value::Null, &json!("furniture/bench.glb")]);
    workshop.assert_state("up_to_date", 0);
    workshop.put("furniture/bench.glb", bench("chair.glb"));
    workshop.assert_state("out_of_date", 1);
}

#[test]
fn an_export_is_late_when_the_size_of_its_placed_file_changes() {
    let workshop = Workshop::new();
    let bench = fs::read(demo().join("chair_simple.glb")).unwrap();
    workshop.put("furniture/bench.glb", bench);
    workshop.put("furniture/room.kasset", room_of("bench.glb"));
    ended(&workshop.run(&["export", "furniture/room.kasset"]), 0);
    ended(&workshop.run(&["trust"]), 0);
    workshop.assert_state("up_to_date", 0);
    // Another line of the project changes nothing of it.
    workshop.put("kassets.toml", "[limits]\ntriangles = 1000000\n");
    workshop.assert_state("up_to_date", 0);
    let scaled = "[scale]\n\"furniture/bench.glb\" = 2\n\n[limits]\ntriangles = 1000000\n";
    workshop.put("kassets.toml", scaled);
    workshop.assert_state("out_of_date", 1);
}

/// A yard whose pieces a hand placed.
const YARD: &str = "\
local feet = require('./feet.kasset')
return ka.model({ version = 1, placed = './yard.placed.toml', make = function()
	return ka.part('yard', {
		feet:make():move(1, 0, 0),
		feet:make():move(3, 0, 0):named('feet_2'),
	})
end })
";

fn places(turn: u32) -> String {
    format!(
        "\
version = 1

[[placed]]
key = \"yard/feet\"
at = [0.5, 0, 2]
turn = {turn}
was = [1, 0, 0]

[[placed]]
key = \"yard/feet_k7m2\"
model = \"./feet.kasset\"
at = [-1, 0, 0]

[[placed]]
key = \"yard/feet_2\"
gone = true
"
    )
}

#[test]
fn a_place_changes_the_number_of_an_export() {
    let workshop = Workshop::new();
    let file = "furniture/yard.placed.toml";
    workshop.put("furniture/yard.kasset", YARD);
    workshop.put(file, places(15));
    ended(&workshop.run(&["export", "furniture/yard.kasset"]), 0);
    ended(&workshop.run(&["trust"]), 0);
    let (_, record) = workshop.record("furniture/yard.glb");
    assert!(record.contains(&format!("{file:?}")), "{record}");
    assert!(record.contains("\"yard/feet_k7m2\""), "{record}");
    assert!(!record.contains("\"yard/feet_2\""), "{record}");
    workshop.assert_state("up_to_date", 0);
    workshop.put(file, places(20));
    workshop.assert_state("out_of_date", 1);
    workshop.put(file, places(15));
    workshop.assert_state("up_to_date", 0);
}

#[test]
fn a_setting_that_is_kept_makes_an_export_late() {
    let workshop = Workshop::new();
    let feet = "\
return ka.model({
	version = 1,
	settings = { ka.length('high', 0.4, { min = 0.1, max = 1 }) },
	make = function(s)
		return ka.part('feet', { ka.box(0.1, s.high, 0.1) })
	end,
})
";
    let file = "furniture/yard.placed.toml";
    let kept = |high: &str| {
        let place = "version = 1\n\n[[placed]]\nkey = \"yard/feet\"\nturn = 15\n";
        format!("{place}settings = {{ high = {high} }}\n")
    };
    workshop.put("furniture/feet.kasset", feet);
    workshop.put("furniture/yard.kasset", YARD);
    workshop.put(file, kept("0.4"));
    ended(&workshop.run(&["export", "furniture/yard.kasset"]), 0);
    ended(&workshop.run(&["trust"]), 0);
    workshop.assert_state("up_to_date", 0);
    workshop.put(file, kept("0.5"));
    workshop.assert_state("out_of_date", 1);
    workshop.put(file, kept("0.4"));
    workshop.assert_state("up_to_date", 0);
}

#[test]
fn what_is_meant_leaves_the_number_of_an_export() {
    let workshop = Workshop::new();
    let file = "furniture/yard.placed.toml";
    workshop.put("furniture/yard.kasset", YARD);
    workshop.put(file, places(15));
    ended(&workshop.run(&["export", "furniture/yard.kasset"]), 0);
    ended(&workshop.run(&["trust"]), 0);
    let meant = |turn| {
        let is_right = "was = [1, 0, 0]\nmeant = [\"air\"]\n";
        places(turn).replace("was = [1, 0, 0]\n", is_right)
    };
    workshop.put(file, meant(15));
    workshop.assert_state("up_to_date", 0);
    // The rest of the text still counts.
    workshop.put(file, meant(20));
    workshop.assert_state("out_of_date", 1);
}

#[test]
fn an_export_follows_a_model_that_its_places_alone_name() {
    let workshop = Workshop::new();
    let (places, post) = ("furniture/yard.placed.toml", "furniture/post.kasset");
    let model = FEET.replace("'feet'", "'post'");
    let text = "\
version = 1

[[placed]]
key = \"yard/post_k7m2\"
model = \"./post.kasset\"
";
    workshop.put("furniture/yard.kasset", YARD);
    workshop.put(post, &model);
    workshop.put(places, text);
    ended(&workshop.run(&["export", "furniture/yard.kasset"]), 0);
    ended(&workshop.run(&["trust"]), 0);
    let (_, record) = workshop.record("furniture/yard.glb");
    assert!(record.contains(&format!("{post:?}")), "{record}");
    workshop.assert_state("up_to_date", 0);
    workshop.put(post, model.replace("0.4", "0.5"));
    workshop.assert_state("out_of_date", 1);
    workshop.put(post, &model);
    workshop.assert_state("up_to_date", 0);

    // The text goes away, and comes back.
    fs::remove_file(workshop.at(places)).unwrap();
    workshop.assert_state("out_of_date", 1);
    workshop.put(places, text);
    workshop.assert_state("up_to_date", 0);
}

#[test]
fn an_engine_gets_what_a_hand_placed() {
    let workshop = Workshop::new();
    workshop.put("furniture/yard.kasset", YARD);
    workshop.put("furniture/yard.placed.toml", places(15));
    let args = ["export", "furniture/yard.kasset", "--engine"];
    ended(&workshop.run(&args), 0);
    let yard = workshop.at("kassets/build/outputs/furniture.yard.json");
    let yard: Value = serde_json::from_slice(&fs::read(yard).unwrap()).unwrap();
    let nodes = yard["nodes"].as_array().unwrap().iter();
    let ids: Vec<&str> = nodes.filter_map(|it| it["id"].as_str()).collect();
    // The root, then those of the script, then the one that was put down.
    assert_eq!(ids, ["", "feet", "feet_k7m2"]);
}

#[test]
fn an_inspection_lists_what_a_hand_placed() {
    let workshop = Workshop::new();
    workshop.put("furniture/yard.kasset", YARD);
    workshop.put("furniture/yard.placed.toml", places(15));
    let output = workshop.run(&["inspect", "furniture/yard.kasset", "--json"]);
    ended(&output, 0);
    let found = document(&output);
    let expected = json!([
        {
            "part": "yard/feet",
            "line": 3,
            "at": [0.5, 0.0, 2.0],
            "turn": 15.0,
            "given": [1.0, 0.0, 0.0],
            "model": null,
        },
        {
            "part": "yard/feet_k7m2",
            "line": 9,
            "at": [-1.0, 0.0, 0.0],
            "turn": 0.0,
            "given": null,
            "model": "./feet.kasset",
        },
        {
            "part": "yard/feet_2",
            "line": 14,
            "at": null,
            "turn": 0.0,
            "given": [3.0, 0.0, 0.0],
            "model": null,
        },
    ]);
    assert_eq!(found["placed"], expected);
    assert_eq!(found["findings"], json!([]));

    let report = text(&workshop.run(&["inspect", "furniture/yard.kasset"]).stdout);
    let said = report
        .split("\n\n")
        .find(|it| it.starts_with("placed by hand"));
    let expected = "\
placed by hand (3)
  part            at          turn  in place of
  yard/feet       0.5, 0, 2   15    1, 0, 0
  yard/feet_k7m2  -1, 0, 0          nothing: it is ./feet.kasset
  yard/feet_2     taken away        3, 0, 0";
    assert_eq!(said, Some(expected), "{report}");
    // Nothing is said of a script that asks for none.
    let output = workshop.run(&["inspect", "furniture/feet.kasset", "--json"]);
    assert_eq!(document(&output)["placed"], json!([]));
}

#[test]
fn a_date_alone_changes_nothing() {
    let workshop = Workshop::exported();
    let later = SystemTime::now() + Duration::from_secs(86_400);
    for path in workshop.files().into_keys() {
        let file = fs::File::options().append(true).open(path).unwrap();
        file.set_modified(later).unwrap();
    }
    workshop.assert_state("up_to_date", 0);
    let before = workshop.files();
    assert_eq!(workshop.all(&[], 0)["written"], false);
    assert_eq!(workshop.files(), before);
}

#[test]
fn check_only_says_and_ends_with_1() {
    let workshop = Workshop::exported();
    let wide = STOOL.replace("0.4,", "0.5,");
    workshop.put("furniture/stool.kasset", wide);
    ended(&workshop.run(&["trust", "--remove"]), 0);
    let before = workshop.files();
    let output = workshop.run(&["export", "--all", "--check"]);
    ended(&output, 1);
    let said = "out of date: furniture/stool.glb\n\n1 export: 0 up to date, 1 out of date\n";
    assert_eq!(text(&output.stdout), said);
    assert_eq!(workshop.files(), before);
    // From another folder of the project, all the same.
    let folder = ["--folder", "furniture"];
    ended(
        &workshop.run(&[&["export", "--all", "--check"][..], &folder].concat()),
        1,
    );

    // A record that is not understood is not an export that is out of date.
    workshop.put("kassets/exports/later.toml", "version = 2\n");
    let output = workshop.run(&["export", "--all", "--check"]);
    ended(&output, 3);
    assert!(text(&output.stdout).contains("kassets/exports/later.toml"));

    let empty = Workshop::new();
    let output = empty.run(&["export", "--all", "--check"]);
    ended(&output, 0);
    assert_eq!(text(&output.stdout), "no export in the project\n");
}

/// What `--all --check` says of the only export of a project: its text, its code, and its state and
/// counts in `--json`. The window counts from the same judgment, under the same words.
#[track_caller]
fn checked_alike(workshop: &Workshop, line: &str) {
    let before = workshop.files();
    let output = workshop.run(&["export", "--all", "--check"]);
    ended(&output, 3);
    let said = format!("{line}\n\n1 export: 0 up to date, 0 out of date, 1 to look at\n");
    assert_eq!(text(&output.stdout), said);
    let output = workshop.run(&["export", "--all", "--check", "--json"]);
    ended(&output, 3);
    let all = document(&output);
    let counts = json!({
        "exports": 1,
        "up_to_date": 0,
        "out_of_date": 0,
        "to_look_at": 1,
        "unknown": 0,
        "written": 0
    });
    assert_eq!(all["counts"], counts, "{all}");
    assert_eq!(workshop.files(), before, "nothing is written");
    assert_eq!(all["exports"][0]["state"], "to_look_at", "{all}");
}

#[test]
fn a_file_that_is_gone_is_counted_alike_by_the_window_and_the_command() {
    let line = "warning: furniture/stool.glb: it is nowhere in the project. Export it again, or \
                take its record away";
    let workshop = Workshop::exported();
    fs::remove_file(workshop.at(FILE)).unwrap();
    checked_alike(&workshop, line);
    // Whatever its script: it is not made again.
    workshop.put("furniture/feet.kasset", format!("{FEET}\n-- more\n"));
    checked_alike(&workshop, line);
}

#[test]
fn a_file_changed_by_hand_is_counted_alike_by_the_window_and_the_command() {
    let line = "warning: furniture/stool.glb: something else has written it since it was \
                exported: it is left";
    let workshop = Workshop::exported();
    let mut bytes = fs::read(workshop.at(FILE)).unwrap();
    bytes.push(b'x');
    workshop.put(FILE, bytes);
    checked_alike(&workshop, line);
    workshop.put("furniture/feet.kasset", format!("{FEET}\n-- more\n"));
    checked_alike(&workshop, line);
}

/// A project of before 1.4: its record was written when a model was a `.luau` file.
#[test]
fn all_says_the_new_name_of_a_model_of_before() {
    let workshop = Workshop::exported();
    let (old, new) = ("furniture/stool.luau", "furniture/stool.kasset");
    for (path, bytes) in workshop.files() {
        if path.starts_with(workshop.at("kassets/exports")) {
            fs::write(&path, text(&bytes).replace(new, old)).unwrap();
        }
    }
    let says = |what: &str| {
        let before = workshop.files();
        for args in [&["export", "--all"][..], &["export", "--all", "--check"]] {
            let output = workshop.run(args);
            ended(&output, 3);
            let said = text(&output.stdout);
            assert!(said.contains("furniture/stool.glb: ") && said.contains(what));
            assert!(!said.contains("--detail") && !said.contains("nobody can tell whether"));
            let output = workshop.run(&[args, &["--json"]].concat());
            ended(&output, 3);
            let problem = &document(&output)["exports"][0]["problem"];
            assert!(problem.as_str().unwrap().contains(what), "{problem}");
        }
        assert_eq!(workshop.files(), before);
    };
    fs::rename(workshop.at(new), workshop.at(old)).unwrap();
    says(
        "its script is furniture/stool.luau, and a model is a .kasset file: rename it to furniture/stool.kasset",
    );
    fs::rename(workshop.at(old), workshop.at(new)).unwrap();
    says(
        "its record says furniture/stool.luau, and a model is a .kasset file: write furniture/stool.kasset in kassets/exports/",
    );
}

#[test]
fn all_writes_again_what_is_out_of_date() {
    let workshop = Workshop::exported();
    workshop.keep("Blue", &blue(0.5));
    let stool = ["export", "furniture/stool.kasset"];
    ended(
        &workshop.run(&[&stool[..], &["--variant", "Blue"]].concat()),
        0,
    );
    let own = ["--set", "width=0.35", "--to", "narrow.glb"];
    ended(&workshop.run(&[&stool[..], &own].concat()), 0);
    workshop.put("other.kasset", FEET);
    ended(&workshop.run(&["export", "other.kasset"]), 0);

    let deeper = STOOL.replace("0.04, 0.3", "0.04, 0.32");
    workshop.put("furniture/stool.kasset", deeper);
    let before = workshop.files();
    let output = workshop.run(&["export", "--all"]);
    ended(&output, 0);
    let said = "written: furniture/stool-blue.glb\nwritten: furniture/stool.glb\n\
                written: narrow.glb\n\n4 exports: 4 up to date (3 written now), 0 out of date\n";
    assert_eq!(text(&output.stdout), said);
    let after = workshop.files();
    assert!(before.keys().eq(after.keys()), "no file comes nor goes");
    let changed = before.iter().filter(|(path, was)| after[*path] != **was);
    let changed: Vec<_> = changed.map(|(path, _)| path.clone()).collect();
    assert_eq!(changed.len(), 6, "{changed:?}");
    // Each with its own settings.
    assert_eq!(workshop.width("narrow.glb"), 0.35);
    assert_eq!(workshop.width("furniture/stool-blue.glb"), 0.5);
    ended(&workshop.run(&["export", "--all", "--check"]), 0);
    ended(&workshop.run(&["export", "--all"]), 0);
    assert_eq!(workshop.files(), after);

    // One that cannot be made does not stop the others, and keeps its file.
    workshop.put("other.kasset", "error('no more')");
    let wider = STOOL.replace("0.04, 0.3", "0.04, 0.33");
    workshop.put("furniture/stool.kasset", wider);
    let output = workshop.run(&["export", "--all"]);
    ended(&output, 1);
    let said = text(&output.stdout);
    assert!(
        said.contains("error: other.glb: other.kasset:1: "),
        "{said}"
    );
    assert!(said.contains("4 exports: 3 up to date (3 written now), 1 out of date"));
    let now = workshop.files();
    assert_eq!(
        now[&workshop.at("other.glb")],
        after[&workshop.at("other.glb")]
    );
}

#[test]
fn a_file_that_is_no_export_is_not_written_over() {
    let workshop = Workshop::new();
    let stool = ["export", "furniture/stool.kasset"];
    // One that an artist made.
    let mine = fs::read(demo().join("chair.glb")).unwrap();
    workshop.put(FILE, &mine);
    let before = workshop.files();
    let output = workshop.run(&stool);
    ended(&output, 2);
    assert!(text(&output.stderr).contains("no export of this project"));
    assert_eq!(workshop.files(), before);
    fs::remove_file(workshop.at(FILE)).unwrap();
    ended(&workshop.run(&stool), 0);

    // One of another script, or of a variant, and other settings when no file is named.
    workshop.keep("Blue", &blue(0.5));
    let before = workshop.files();
    for args in [
        &["export", "furniture/feet.kasset", "--to", FILE][..],
        &[&stool[..], &["--variant", "Blue", "--to", FILE]].concat(),
        &[&stool[..], &["--set", "width=0.5"]].concat(),
    ] {
        let output = workshop.run(args);
        ended(&output, 2);
        assert!(text(&output.stderr).contains(&workshop.record(FILE).0));
        assert_eq!(workshop.files(), before);
    }

    // What somebody made of it since is left, by `--all` too.
    workshop.put(FILE, &mine);
    workshop.put("furniture/feet.kasset", format!("{FEET}\n-- more\n"));
    let before = workshop.files();
    ended(&workshop.run(&stool), 2);
    let entry = workshop.all(&["--trust"], 1);
    let error = &entry["error"];
    assert!(
        error["message"]
            .as_str()
            .unwrap()
            .contains("something else")
    );
    assert_eq!(workshop.files(), before);
}

#[test]
fn an_export_that_was_moved_is_found() {
    let workshop = Workshop::exported();
    let moved = "old/seat.glb";
    fs::create_dir(workshop.at("old")).unwrap();
    fs::rename(workshop.at(FILE), workshop.at(moved)).unwrap();
    let before = workshop.files();
    let entry = workshop.all(&["--check"], 0);
    assert_eq!(
        (&entry["file"], &entry["moved_from"], &entry["state"]),
        (&json!(moved), &json!(FILE), &json!("up_to_date"))
    );
    assert_eq!(workshop.files(), before);

    // With a copy beside it, nothing is guessed.
    fs::copy(workshop.at(moved), workshop.at("old/copy.glb")).unwrap();
    let before = workshop.files();
    for more in [&["--check"][..], &[]] {
        let entry = workshop.all(more, 3);
        assert_eq!(entry["moved_from"], json!(null));
        let problem = entry["problem"].as_str().unwrap();
        assert!(problem.contains("old/copy.glb, old/seat.glb"), "{problem}");
    }
    assert_eq!(workshop.files(), before);
    fs::remove_file(workshop.at("old/copy.glb")).unwrap();

    // Its record follows it, and it is written again there.
    workshop.all(&[], 0);
    workshop.record(moved);
    fs::rename(workshop.at(moved), workshop.at(FILE)).unwrap();
    workshop.put("furniture/feet.kasset", format!("{FEET}\n-- more\n"));
    let entry = workshop.all(&[], 0);
    assert_eq!(
        (&entry["file"], &entry["written"]),
        (&json!(FILE), &json!(true))
    );
    assert!(!workshop.at(moved).exists());
    workshop.assert_state("up_to_date", 0);

    // Taken away, it is said, and not made again unasked.
    fs::remove_file(workshop.at(FILE)).unwrap();
    let entry = workshop.all(&[], 3);
    assert!(entry["problem"].as_str().unwrap().contains("nowhere"));
    assert!(!workshop.at(FILE).exists());
}

#[test]
fn a_project_that_is_not_trusted_writes_nothing() {
    let workshop = Workshop::exported();
    ended(&workshop.run(&["trust", "--remove"]), 0);
    workshop.put("furniture/feet.kasset", format!("{FEET}\n-- more\n"));
    let before = workshop.files();
    let output = workshop.run(&["export", "--all"]);
    ended(&output, 1);
    let said = text(&output.stdout);
    assert!(said.contains("out of date: furniture/stool.glb\nnot run: 1 script"));
    assert!(said.contains("is not trusted"), "{said}");
    let output = workshop.run(&["export", "--all", "--json"]);
    ended(&output, 1);
    let not_run = &document(&output)["scripts_not_run"];
    assert_eq!(not_run["scripts"], json!(["furniture/stool.kasset"]));
    assert_eq!(workshop.files(), before);
    assert_eq!(workshop.all(&["--trust"], 0)["written"], true);
    // It was for that time only.
    workshop.put("furniture/feet.kasset", FEET);
    ended(&workshop.run(&["export", "--all"]), 1);
}

#[test]
fn an_export_out_of_the_project_has_no_record() {
    let workshop = Workshop::new();
    let outside = TempDir::new().unwrap();
    let to = outside.path().join("stool.glb");
    let args = [
        "export",
        "furniture/stool.kasset",
        "--to",
        to.to_str().unwrap(),
    ];
    let before = workshop.files();
    let output = workshop.run(&[&args[..], &["--json"]].concat());
    ended(&output, 0);
    let said = document(&output);
    assert_eq!(said["record"], json!(null));
    assert_eq!(text(&output.stderr).lines().count(), 1);
    assert!(text(&output.stderr).contains("out of the project"));
    assert_eq!(workshop.files(), before);
    assert!(fs::read(&to).unwrap().starts_with(b"glTF"));

    // There too, the file of somebody is left.
    fs::copy(demo().join("chair.glb"), &to).unwrap();
    let mine = fs::read(&to).unwrap();
    if !mine.windows(7).any(|it| it == b"Kassets") {
        ended(&workshop.run(&args), 2);
        assert_eq!(fs::read(&to).unwrap(), mine);
    }
}

#[test]
fn what_cannot_be_exported_is_said_before_the_script_runs() {
    let workshop = Workshop::new();
    // It would be an error of the script if it were run.
    workshop.put("broken.kasset", "error('it runs')\nreturn ka.model({})");
    fs::copy(demo().join("chair.glb"), workshop.at("chair.glb")).unwrap();
    let before = workshop.files();
    for (args, code, what) in [
        (&["broken.kasset", "--to", "a.fbx"][..], 1, "it runs"),
        (&["broken.kasset", "--to", "a.obj"], 2, "only GLB and FBX"),
        (&["broken.kasset", "--to", "nowhere/a.glb"], 3, "nowhere"),
        (&["broken.kasset", "--variant", "None"], 2, "no variant"),
        (&["chair.glb"], 2, "only the model of a script"),
        (&["broken.kasset", "--all"], 2, "cannot be used with"),
        (&["broken.kasset", "--check"], 2, "cannot be used with"),
        (&["--check"], 2, "--all"),
        (&["--all", "--set", "a=1"], 2, "cannot be used with"),
        (&[], 2, "required"),
        (&["broken.kasset"], 1, "it runs"),
    ] {
        let output = workshop.run(&[&["export"][..], args].concat());
        ended(&output, code);
        let said = text(&output.stderr);
        assert!(said.contains(what), "{args:?}: {said}");
        assert_eq!(workshop.files(), before);
    }
}

#[test]
fn a_text_that_is_not_saved_is_in_no_export() {
    let workshop = Workshop::exported();
    let script = fs::canonicalize(workshop.at("furniture/stool.kasset")).unwrap();
    let state = workshop.home.path().join("kassets/state.toml");
    let text = Text {
        script: script.clone(),
        model: script,
        base: number_of(STOOL),
        text: STOOL.replace("0.4,", "0.6,").into(),
        over: None,
    };
    Unsaved::beside(&state).keep(&text).unwrap();
    assert!(state.with_file_name("texts").is_dir());

    workshop.assert_state("up_to_date", 0);
    let before = workshop.files();
    workshop.all(&[], 0);
    ended(&workshop.run(&["export", "furniture/stool.kasset"]), 0);
    assert_eq!(workshop.files(), before);
}

#[test]
fn the_first_export_of_a_repository_goes_to_its_root() {
    // The `.git` of a worktree, or of a submodule, is a file.
    for is_file in [false, true] {
        for (from, script) in [
            ("", "furniture/stool.kasset"),
            ("furniture", "stool.kasset"),
        ] {
            let workshop = Workshop::bare();
            if is_file {
                workshop.put(".git", "gitdir: ../elsewhere\n");
            } else {
                fs::create_dir(workshop.at(".git")).unwrap();
            }
            let root = workshop.real("");
            assert_eq!(
                workshop.exports_from(from, &[script]),
                (root.clone(), FILE.to_owned())
            );
            assert!(workshop.at("kassets/exports").is_dir());
            assert!(!workshop.at("furniture/kassets").exists());
            assert!(workshop.at(FILE).is_file());
            workshop.assert_state("up_to_date", 0);
            assert_eq!(workshop.trusts_from("furniture"), root);
        }
    }

    // It is so before anything is kept, and what the script may read follows.
    let workshop = Workshop::bare();
    workshop.put(".git", "gitdir: ../elsewhere\n");
    workshop.put("furniture/high.kasset", HIGH_STOOL);
    workshop.put("parts/feet.kasset", FEET);
    let before = workshop.files();
    assert_eq!(workshop.trusts_from("furniture"), workshop.real(""));
    ended(&workshop.run(&["inspect", "furniture/high.kasset"]), 0);
    assert_eq!(workshop.files(), before);
}

#[test]
fn a_script_without_a_repository_is_as_before() {
    let workshop = Workshop::bare();
    workshop.put("furniture/high.kasset", HIGH_STOOL);
    workshop.put("parts/feet.kasset", FEET);
    let furniture = workshop.real("furniture");
    assert_eq!(workshop.trusts_from("furniture"), furniture);
    // What is above its folder is not read.
    ended(&workshop.run(&["export", "furniture/high.kasset"]), 1);
    assert_eq!(
        workshop.exports_from("", &["furniture/stool.kasset"]),
        (furniture, "stool.glb".to_owned())
    );
    assert!(workshop.at("furniture/kassets/exports").is_dir());
    assert!(!workshop.at("kassets").exists());
}

#[test]
fn the_folder_that_is_given_is_the_project() {
    let workshop = Workshop::bare();
    fs::create_dir(workshop.at(".git")).unwrap();
    workshop.put("furniture/high.kasset", HIGH_STOOL);
    workshop.put("parts/feet.kasset", FEET);
    let given = ["--folder", "furniture"];
    let run = |args: &[&str]| workshop.run(&[args, &given].concat());
    // Nothing around it is read, by any of the commands that run a script.
    for verb in ["inspect", "validate", "export"] {
        let output = run(&[verb, "furniture/high.kasset"]);
        ended(&output, 1);
        assert!(!workshop.at("furniture/kassets").exists());
    }
    assert_eq!(
        workshop.exports_from("", &["furniture/stool.kasset", "--folder", "furniture"]),
        (workshop.real("furniture"), "stool.glb".to_owned())
    );
    assert!(workshop.at("furniture/kassets/exports").is_dir());
    assert!(!workshop.at("kassets").exists());

    // So is it for the files of the project that are written without a script.
    let views = Workshop::bare();
    fs::create_dir(views.at(".git")).unwrap();
    let seat = ["categories", "move", "furniture/chair.glb", "--to", "Seats"];
    fs::copy(demo().join("chair.glb"), views.at("furniture/chair.glb")).unwrap();
    ended(&views.run(&[&seat[..], &given].concat()), 0);
    assert!(views.at("furniture/kassets.toml").is_file());
    assert!(!views.at("kassets.toml").exists());
}

#[test]
fn an_export_made_before_in_a_folder_of_a_repository_is_found_there() {
    let workshop = Workshop::bare();
    let first = workshop.exports_from("", &["furniture/stool.kasset"]);
    fs::create_dir(workshop.at(".git")).unwrap();
    let before = workshop.files();
    assert_eq!(
        workshop.exports_from("", &["furniture/stool.kasset"]),
        first
    );
    assert_eq!(workshop.trusts_from("furniture"), first.0);
    assert_eq!(workshop.files(), before);
}

#[test]
fn an_fbx_is_exported_with_its_pictures_beside() {
    const FBX: &str = "furniture/stool.fbx";
    let workshop = Workshop::new();
    ended(&workshop.run(&["trust"]), 0);
    let args = ["export", "furniture/stool.kasset", "--to", FBX];
    let output = workshop.run(&[&args[..], &["--json"]].concat());
    ended(&output, 0);
    let said = document(&output);
    assert_eq!(said["file"], FBX);
    assert_eq!(said["lost"], json!([]));
    let (record, _) = workshop.record(FBX);
    assert_eq!(said["record"], record);
    let pictures = || {
        let there = fs::read_dir(workshop.at("furniture/stool_textures")).unwrap();
        there.count()
    };
    assert_eq!(pictures(), 1);

    // It is read as any file, with the picture of the script.
    let output = workshop.run(&["inspect", FBX, "--json"]);
    ended(&output, 0);
    let read = document(&output);
    assert_eq!(read["findings"], json!([]));
    assert_eq!(read["textures"].as_array().unwrap().len(), 1);
    assert!((workshop.width(FBX) - 0.4).abs() < 1e-6);

    // It is out of date and written again as a GLB is.
    workshop.assert_state("up_to_date", 0);
    workshop.put("furniture/textures/oak.png", picture([20, 200, 50]));
    workshop.assert_state("out_of_date", 1);
    assert_eq!(workshop.all(&[], 0)["written"], true);
    workshop.assert_state("up_to_date", 0);

    // Out of the project too, where a picture that somebody changed is named.
    let outside = TempDir::new().unwrap();
    let to = outside.path().join("stool.fbx");
    let args = [
        "export",
        "furniture/stool.kasset",
        "--to",
        to.to_str().unwrap(),
    ];
    ended(&workshop.run(&args), 0);
    let folder = outside.path().join("stool_textures");
    let beside = fs::read_dir(folder)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    fs::write(&beside, "theirs").unwrap();
    let refused = workshop.run(&args);
    ended(&refused, 2);
    let name = beside.file_name().unwrap().to_str().unwrap().to_owned();
    assert!(text(&refused.stderr).contains(&name));
    assert_eq!(fs::read(&beside).unwrap(), b"theirs");

    let help = workshop.run(&["export", "--help"]);
    assert!(text(&help.stdout).contains(".fbx"));
}

#[test]
fn an_export_is_said_as_one() {
    let workshop = Workshop::exported();
    workshop.put("furniture/stool_of_another.glb", "");
    let export = json!([{"file": FILE, "script": "furniture/stool.kasset"}]);
    let files = json!(["furniture/stool_of_another.glb"]);
    let found = document(&workshop.run(&["search", "stool", "--json"]));
    assert_eq!(found["models"], json!(["furniture/stool.kasset"]));
    assert_eq!((&found["files"], &found["exports"]), (&files, &export));
    let listed = document(&workshop.run(&["categories", "--json"]));
    let models = json!(["furniture/feet.kasset", "furniture/stool.kasset"]);
    assert_eq!(listed["categories"][0]["models"], models);
    assert_eq!((&listed["files"], &listed["exports"]), (&files, &export));

    // The paths are of what is worked on; the export is said beside them.
    let found = workshop.run(&["search", "stool"]);
    let paths = "furniture/stool.kasset\nfurniture/stool_of_another.glb\n";
    assert_eq!(text(&found.stdout), paths);
    let said = "note: furniture/stool.glb: an export of furniture/stool.kasset\n";
    assert_eq!(text(&found.stderr), said);
    let listed = text(&workshop.run(&["categories"]).stdout);
    let said = "2  Furniture\nbeside the models: 1 file, 1 export\n";
    assert_eq!(listed, said);

    // Changed by hand, it is a file that nobody knows.
    workshop.put(FILE, "by hand");
    let found = document(&workshop.run(&["search", "stool", "--json"]));
    assert_eq!(found["exports"], json!([]));
    assert_eq!(found["files"].as_array().unwrap().len(), 2);
}

const NO_LABEL: &str = "the labels are not written: the parts go by their names";

/// The stool with a label on its feet.
fn labelled_feet() -> String {
    let feet = "feet:make({}):named('feet', { label = 'What it stands on' })";
    STOOL.replace("feet:make({})", feet)
}

#[test]
fn a_label_is_said_to_be_lost() {
    let workshop = Workshop::new();
    // Two labels, and one sentence.
    let seat = ":paint(wood) }):named('seat', { label = 'Where one sits' }),";
    let both = labelled_feet().replace(":paint(wood) }),", seat);
    workshop.put("furniture/stool.kasset", both);
    let export = ["export", "furniture/stool.kasset", "--json"];
    for file in ["furniture/stool.glb", "furniture/stool.fbx"] {
        let output = workshop.run(&[&export[..], &["--to", file]].concat());
        ended(&output, 0);
        assert_eq!(document(&output)["lost"], json!([NO_LABEL]), "{file}");
        assert_eq!(text(&output.stderr).matches(NO_LABEL).count(), 1, "{file}");
        // The names are there, and nothing else of it.
        let output = workshop.run(&["inspect", file, "--json"]);
        ended(&output, 0);
        let read = document(&output);
        let parts = read["parts"].as_array().unwrap();
        let paths: Vec<_> = parts.iter().map(|it| it["path"].clone()).collect();
        assert_eq!(paths, ["stool", "stool/seat", "stool/feet"], "{file}");
        assert!(parts.iter().all(|it| it["label"].is_null()), "{file}");
    }

    // A variant that hides the only part with a label loses none.
    workshop.put("furniture/stool.kasset", labelled_feet());
    workshop.keep("Blue", &blue(0.5));
    let hidden = Settings {
        hidden: true,
        ..Settings::default()
    };
    let mut alone = Changes::default();
    alone.put(Target::Object("stool/feet".into()), hidden);
    workshop.keep("Seat alone", &alone);
    for (variant, lost) in [("Blue", json!([NO_LABEL])), ("Seat alone", json!([]))] {
        let asked = ["--variant", variant];
        let output = workshop.run(&[&export[..], &asked].concat());
        ended(&output, 0);
        assert_eq!(document(&output)["lost"], lost, "{variant}");
        // An inspection says it before.
        let inspect = ["inspect", "furniture/stool.kasset", "--json"];
        let output = workshop.run(&[&inspect[..], &asked].concat());
        ended(&output, 0);
        let said = text(&output.stderr).matches(NO_LABEL).count();
        assert_eq!(said, lost.as_array().unwrap().len(), "{variant}");
    }
}

/// The text of the script is another one, and the file that is written again is the same.
#[test]
fn a_new_label_puts_an_export_out_of_date() {
    let workshop = Workshop::exported();
    let before = fs::read(workshop.at(FILE)).unwrap();
    workshop.put("furniture/stool.kasset", labelled_feet());
    workshop.assert_state("out_of_date", 1);
    let output = workshop.run(&["export", "--all"]);
    ended(&output, 0);
    assert_eq!(text(&output.stderr).matches(NO_LABEL).count(), 1);
    assert!(fs::read(workshop.at(FILE)).unwrap() == before);
    workshop.assert_state("up_to_date", 0);
}

/// What a part says of how far its pieces may be is for the limits: the file is the same, and nothing is
/// lost.
#[test]
fn what_a_part_allows_is_not_in_the_export() {
    let workshop = Workshop::new();
    let export = |file: &str| {
        let asked = ["export", "furniture/stool.kasset", "--json", "--to", file];
        let output = workshop.run(&asked);
        ended(&output, 0);
        assert_eq!(document(&output)["lost"], json!([]), "{file}");
        fs::read(workshop.at(file)).unwrap()
    };
    let allowing = STOOL.replace(":paint(wood) }),", ":paint(wood) }, { apart = 0.03 }),");
    assert_ne!(allowing, STOOL);
    for file in ["furniture/stool.glb", "furniture/stool.fbx"] {
        let before = export(file);
        workshop.put("furniture/stool.kasset", &allowing);
        let after = export(file);
        workshop.put("furniture/stool.kasset", STOOL);
        assert!(after == before, "{file}");
    }
}

const TYRE: &str = "\
local rubber = ka.material('rubber', { texture = { color = 'textures/rubber.png' } })
local steel = ka.material('steel', { tint = '#888888', metallic = 1 })

return ka.model({ version = 1, make = function()
	return ka.part('tyre', {
		ka.part('tread', { ka.box(0.6, 0.6, 0.2):paint(rubber) }),
		ka.part('wheel', { ka.box(0.4, 0.4, 0.22):paint(steel) }),
	})
end })
";

const RIM: &str = "\
local steel = ka.material('steel', { tint = '#888888', metallic = 1 })

return ka.model({ version = 1, make = function()
	return ka.part('rim', { ka.box(0.4, 0.4, 0.1):paint(steel) })
end })
";

/// Where the models of [`repository`] go, from its project.
const MODELS: &str = "../Assets/Models";
const TYRE_FBX: &str = "../Assets/Models/parts/Tyre/Tyre.fbx";

/// A repository whose project is `kit/`, and whose models go out of it, in `Assets/Models/`, as an
/// engine wants them.
fn repository(export: &str) -> Workshop {
    let workshop = Workshop {
        project: TempDir::new().unwrap(),
        home: TempDir::new().unwrap(),
    };
    fs::create_dir(workshop.at(".git")).unwrap();
    workshop.put("kit/kassets.toml", export);
    workshop.put("kit/parts/tyre/Tyre.kasset", TYRE);
    workshop.put("kit/parts/tyre/textures/rubber.png", picture([30, 30, 30]));
    workshop.put("kit/parts/Rim.kasset", RIM);
    workshop
}

fn in_models(format: &str) -> String {
    format!("[export]\nmodels = \"{MODELS}\"\nformat = \"{format}\"\n")
}

impl Workshop {
    /// Exports from the project of [`repository`], and gives what is said.
    #[track_caller]
    fn exports_in_kit(&self, args: &[&str], code: i32) -> Value {
        let output = self.run_from("kit", &[&["export", "--json"][..], args].concat());
        ended(&output, code);
        if code == 0 {
            document(&output)
        } else {
            Value::Null
        }
    }

    /// What `--all` says in the project of [`repository`].
    #[track_caller]
    fn all_in_kit(&self, more: &[&str], code: i32) -> Value {
        let output = self.run_from("kit", &[&["export", "--all", "--json"][..], more].concat());
        ended(&output, code);
        document(&output)
    }

    /// The text of the only record of the project of [`repository`] that says this file.
    #[track_caller]
    fn record_in_kit(&self, file: &str) -> (PathBuf, String) {
        let says = format!("file = \"{file}\"\n");
        let records = fs::read_dir(self.at("kit/kassets/exports")).unwrap();
        let mut found = records.filter_map(|record| {
            let path = record.unwrap().path();
            let text = fs::read_to_string(&path).unwrap();
            text.contains(&says).then_some((path, text))
        });
        let one = found.next().expect("it has a record");
        assert!(found.next().is_none());
        one
    }
}

#[test]
fn a_model_goes_in_the_folder_of_the_project() {
    let workshop = repository(&in_models("fbx"));
    let said = workshop.exports_in_kit(&["parts/tyre/Tyre.kasset"], 0);
    assert_eq!(said["file"], TYRE_FBX);
    let folder = workshop.at("Assets/Models/parts/Tyre");
    assert!(folder.join("Tyre.fbx").is_file());
    // Its pictures are in `textures/`, beside it.
    let pictures = fs::read_dir(folder.join("textures")).unwrap();
    assert_eq!(pictures.count(), 1);
    let (record, text) = workshop.record_in_kit(TYRE_FBX);
    assert_eq!(
        said["record"],
        format!(
            "kassets/exports/{}",
            record.file_name().unwrap().to_str().unwrap()
        )
    );
    assert!(
        text.contains("script = \"parts/tyre/Tyre.kasset\"\n"),
        "{text}"
    );
    assert!(!workshop.at("kit/parts/tyre/Tyre.fbx").exists());

    // A variant is in the folder of its model.
    workshop.put(
        "kit/kassets/variants/worn-1a2b.toml",
        "version = 1\nname = \"Worn\"\nmodel = \"parts/tyre/Tyre.kasset\"\n\n\
         [[change]]\non = \"model\"\ntint = \"#555555\"\n",
    );
    let said = workshop.exports_in_kit(&["parts/tyre/Tyre.kasset", "--variant", "Worn"], 0);
    assert_eq!(said["file"], "../Assets/Models/parts/Tyre/Tyre-worn.fbx");
    assert!(folder.join("Tyre-worn.fbx").is_file());
    // Its tint makes another picture: the two share the folder, and none takes the place of another.
    assert_eq!(fs::read_dir(folder.join("textures")).unwrap().count(), 2);

    // Both are known, and up to date; nothing is written to know it.
    let before = workshop.files();
    let all = workshop.all_in_kit(&["--check"], 0);
    assert_eq!(all["counts"]["up_to_date"], 2, "{all}");
    assert_eq!(all["unread_records"], json!([]));
    assert_eq!(workshop.files(), before);
    // Written again the same, they are as they were.
    let again = workshop.exports_in_kit(&["parts/tyre/Tyre.kasset"], 0);
    assert_eq!(again["written"], false);
    assert_eq!(workshop.files(), before);

    // A texture that changes puts it out of date, and `--all` writes it there again.
    let names = |folder: &Path| -> BTreeSet<OsString> {
        let all = fs::read_dir(folder).unwrap();
        all.map(|it| it.unwrap().file_name()).collect()
    };
    let pictures = names(&folder.join("textures"));
    workshop.put("kit/parts/tyre/textures/rubber.png", picture([60, 60, 60]));
    ended(&workshop.run_from("kit", &["trust"]), 0);
    let all = workshop.all_in_kit(&[], 0);
    assert_eq!(all["counts"]["written"], 2, "{all}");
    // Those of before stay: something else may use them.
    let now = names(&folder.join("textures"));
    assert!(
        now.is_superset(&pictures) && now.len() > pictures.len(),
        "{now:?}"
    );
}

#[test]
fn the_folder_of_a_script_is_not_repeated() {
    let workshop = repository(&format!("[export]\nmodels = \"{MODELS}\"\n"));
    workshop.put("kit/Crate.kasset", RIM);
    workshop.put("kit/parts/wheels/Hub.kasset", RIM);
    for (script, file) in [
        // Its folder takes the spelling of the script.
        (
            "parts/tyre/Tyre.kasset",
            "../Assets/Models/parts/Tyre/Tyre.glb",
        ),
        ("parts/Rim.kasset", "../Assets/Models/parts/Rim/Rim.glb"),
        (
            "parts/wheels/Hub.kasset",
            "../Assets/Models/parts/wheels/Hub/Hub.glb",
        ),
        ("Crate.kasset", "../Assets/Models/Crate/Crate.glb"),
    ] {
        let said = workshop.exports_in_kit(&[script], 0);
        assert_eq!(said["file"], file, "{script}");
        let file = file.strip_prefix("../").unwrap();
        assert!(workshop.at(file).is_file(), "{file}");
    }
    assert!(!workshop.at("Assets/Models/parts/tyre").exists());
}

#[test]
fn a_folder_out_of_the_repository_is_refused() {
    use std::os::unix::fs::symlink;

    let outside = TempDir::new().unwrap();
    let away = fs::canonicalize(outside.path()).unwrap();
    let away = away.to_str().unwrap();
    let inside = |workshop: &Workshop| fs::canonicalize(workshop.at("")).unwrap();
    for (name, line, links) in [
        ("an absolute path", None, &[][..]),
        ("above the repository", Some("../../elsewhere"), &[]),
        ("its .git", Some("../.git/models"), &[]),
        ("the folder of Kassets", Some("kassets/models"), &[]),
        ("a link in the middle", Some(MODELS), &[("Assets", "")][..]),
        ("a link at the end", Some(MODELS), &[("Assets/Models", "")]),
    ] {
        let workshop = repository("");
        let line = match line {
            Some(line) => line.to_owned(),
            None => inside(&workshop)
                .join("Assets/Models")
                .to_str()
                .unwrap()
                .to_owned(),
        };
        for (link, _) in links {
            let at = workshop.at(link);
            fs::create_dir_all(at.parent().unwrap()).unwrap();
            symlink(away, at).unwrap();
        }
        workshop.put(
            "kit/kassets.toml",
            format!("[export]\nmodels = \"{line}\"\n"),
        );
        let before = (
            workshop.files(),
            fs::read_dir(outside.path()).unwrap().count(),
        );
        let output = workshop.run_from("kit", &["export", "parts/Rim.kasset"]);
        ended(&output, 3);
        assert!(text(&output.stderr).contains("models"), "{name}");
        let after = (
            workshop.files(),
            fs::read_dir(outside.path()).unwrap().count(),
        );
        assert_eq!(after, before, "{name}: nothing is written");
    }

    // Without a repository, it is in the project.
    let workshop = repository(&in_models("glb"));
    fs::remove_dir(workshop.at(".git")).unwrap();
    let before = workshop.files();
    ended(
        &workshop.run_from("kit", &["export", "parts/Rim.kasset"]),
        3,
    );
    assert_eq!(workshop.files(), before);

    // A link that comes after the first export is not followed.
    let workshop = repository(&in_models("glb"));
    workshop.exports_in_kit(&["parts/Rim.kasset"], 0);
    let rim = workshop.at("Assets/Models/parts/Rim");
    fs::rename(&rim, outside.path().join("Rim")).unwrap();
    symlink(outside.path().join("Rim"), &rim).unwrap();
    workshop.put("kit/parts/Rim.kasset", RIM.replace("0.1)", "0.2)"));
    let before = (
        workshop.files(),
        fs::read(outside.path().join("Rim/Rim.glb")).unwrap(),
    );
    ended(
        &workshop.run_from("kit", &["export", "parts/Rim.kasset"]),
        3,
    );
    ended(&workshop.run_from("kit", &["trust"]), 0);
    workshop.all_in_kit(&[], 3);
    let after = (
        workshop.files(),
        fs::read(outside.path().join("Rim/Rim.glb")).unwrap(),
    );
    assert_eq!(after, before);

    // A record that says another place out of the folder of the models is not understood, and
    // nothing is written on its word.
    let workshop = repository(&in_models("glb"));
    let said = workshop.exports_in_kit(&["parts/Rim.kasset"], 0);
    let file = said["file"].as_str().unwrap().to_owned();
    let (record, text) = workshop.record_in_kit(&file);
    fs::copy(
        workshop.at("Assets/Models/parts/Rim/Rim.glb"),
        outside.path().join("Rim.glb"),
    )
    .unwrap();
    // Each names the file outside, beside the repository.
    let repository = fs::canonicalize(workshop.at("")).unwrap();
    assert_eq!(Path::new(away).parent(), repository.parent());
    let name = Path::new(away).file_name().unwrap().to_str().unwrap();
    let above = format!("../../{name}/Rim.glb");
    let through = format!("../Assets/Models/../../../{name}/Rim.glb");
    let elsewhere = format!("{away}/Rim.glb");
    for written in [above.as_str(), through.as_str(), elsewhere.as_str()] {
        fs::write(&record, text.replace(&file, written)).unwrap();
        workshop.put("kit/parts/Rim.kasset", RIM.replace("0.1)", "0.3)"));
        ended(&workshop.run_from("kit", &["trust"]), 0);
        let before = (
            workshop.files(),
            fs::read(outside.path().join("Rim.glb")).unwrap(),
        );
        let all = workshop.all_in_kit(&[], 3);
        assert_eq!(all["exports"], json!([]), "{written}");
        assert_eq!(
            all["unread_records"].as_array().unwrap().len(),
            1,
            "{written}"
        );
        let after = (
            workshop.files(),
            fs::read(outside.path().join("Rim.glb")).unwrap(),
        );
        assert_eq!(after, before, "{written}");
    }
}

#[test]
fn a_folder_in_another_repository_is_refused() {
    // A path that ends with `/` is a folder, and another one a file, as the `.git` of a submodule.
    for (line, made) in [
        ("../vendor/lib/models", &["vendor/lib/.git/"][..]),
        ("../vendor/lib/models", &["vendor/lib/.git"]),
        ("../vendor/lib", &["vendor/lib/.git/"]),
        ("../vendor/lib/.git/hooks", &["vendor/lib/.git/"]),
        ("../.GIT/models", &[]),
        ("../other/kassets/exports", &[]),
        ("../other/kassets/models", &["other/kassets/variants/"]),
    ] {
        let workshop = repository(&format!("[export]\nmodels = \"{line}\"\n"));
        for path in made {
            match path.strip_suffix('/') {
                Some(folder) => fs::create_dir_all(workshop.at(folder)).unwrap(),
                None => workshop.put(path, "gitdir: elsewhere\n"),
            }
        }
        let before = workshop.files();
        let output = workshop.run_from("kit", &["export", "parts/Rim.kasset"]);
        ended(&output, 3);
        assert!(text(&output.stderr).contains("models"), "{line}");
        assert_eq!(workshop.files(), before, "{line}: nothing is written");
    }
}

#[test]
fn a_repository_at_the_home_folder_is_none() {
    // A false home, which is a repository for its settings, and holds the project.
    let home = TempDir::new().unwrap();
    fs::create_dir(home.path().join(".git")).unwrap();
    let kit = home.path().join("kit");
    fs::create_dir_all(kit.join("parts")).unwrap();
    fs::write(kit.join("parts/Rim.kasset"), RIM).unwrap();
    let export = |line: &str| {
        let toml = format!("[export]\nmodels = \"{line}\"\n");
        fs::write(kit.join("kassets.toml"), toml).unwrap();
        let binary = Path::new(env!("CARGO_BIN_EXE_kassets"));
        let output = command(binary, &kit, &home)
            .args(["export", "parts/Rim.kasset"])
            .output()
            .unwrap();
        println!("{}{}", text(&output.stdout), text(&output.stderr));
        output
    };
    let output = export(MODELS);
    ended(&output, 3);
    let said = text(&output.stderr);
    assert!(said.contains("in no Git repository"), "{said}");
    assert!(!home.path().join("Assets").exists());

    // In the project, it is written.
    ended(&export("Models"), 0);
    assert!(kit.join("Models/parts/Rim/Rim.glb").is_file());
}

#[test]
fn a_folder_that_holds_the_project_is_refused() {
    for line in [".", "./", "..", "../kit"] {
        let workshop = repository(&format!("[export]\nmodels = \"{line}\"\n"));
        let before = workshop.files();
        let output = workshop.run_from("kit", &["export", "parts/Rim.kasset"]);
        ended(&output, 3);
        let said = text(&output.stderr);
        assert!(said.contains("a folder of its own"), "{line}: {said}");
        assert_eq!(workshop.files(), before, "{line}: nothing is written");
    }
}

#[test]
fn a_folder_takes_the_spelling_of_its_script() {
    let workshop = repository(&format!("[export]\nmodels = \"{MODELS}\"\n"));
    workshop.put("kit/parts/tyre/Rim.kasset", RIM);
    let said = workshop.exports_in_kit(&["parts/tyre/Rim.kasset"], 0);
    assert_eq!(said["file"], "../Assets/Models/parts/Tyre/Rim/Rim.glb");
    let said = workshop.exports_in_kit(&["parts/tyre/Tyre.kasset"], 0);
    assert_eq!(said["file"], "../Assets/Models/parts/Tyre/Tyre.glb");
    assert!(!workshop.at("Assets/Models/parts/tyre").exists());
}

#[test]
fn an_export_of_before_is_said_once() {
    let workshop = repository("");
    let said = workshop.exports_in_kit(&["parts/Rim.kasset"], 0);
    assert_eq!(said["file"], "parts/Rim.glb");
    workshop.put("kit/kassets.toml", in_models("glb"));
    let export = |width: &str| {
        workshop.put("kit/parts/Rim.kasset", RIM.replace("0.1)", width));
        let output = workshop.run_from("kit", &["export", "parts/Rim.kasset"]);
        ended(&output, 0);
        text(&output.stderr).contains("stays where it is")
    };
    assert!(export("0.1)"));
    assert!(!export("0.2)"), "it is said again");

    // Not for a file of before that is not there.
    let file = "../Assets/Models/parts/Rim/Rim.glb";
    let (record, _) = workshop.record_in_kit(file);
    fs::remove_file(record).unwrap();
    fs::remove_file(workshop.at(file.strip_prefix("../").unwrap())).unwrap();
    fs::remove_file(workshop.at("kit/parts/Rim.glb")).unwrap();
    assert!(!export("0.3)"), "a file that is not there is said");
}

#[test]
fn a_model_moved_in_the_folder_of_the_models_is_found() {
    let workshop = repository(&in_models("glb"));
    workshop.exports_in_kit(&["parts/Rim.kasset"], 0);
    fs::create_dir_all(workshop.at("Assets/Models/Wheels")).unwrap();
    fs::rename(
        workshop.at("Assets/Models/parts/Rim/Rim.glb"),
        workshop.at("Assets/Models/Wheels/Rim.glb"),
    )
    .unwrap();
    let all = workshop.all_in_kit(&["--check"], 0);
    let export = &all["exports"][0];
    assert_eq!(export["file"], "../Assets/Models/Wheels/Rim.glb", "{all}");
    assert_eq!(export["moved_from"], "../Assets/Models/parts/Rim/Rim.glb");
    // Its record follows it.
    workshop.all_in_kit(&[], 0);
    workshop.record_in_kit("../Assets/Models/Wheels/Rim.glb");
}

#[test]
fn what_is_not_of_kassets_is_left() {
    let workshop = repository(&in_models("fbx"));
    workshop.exports_in_kit(&["parts/tyre/Tyre.kasset"], 0);
    // What an engine puts beside.
    let theirs = [
        ("Assets/Models/parts/Tyre/Tyre.fbx.meta", "guid: 1"),
        ("Assets/Models/parts/Tyre/Rubber.mat", "a material"),
        ("Assets/Models/parts/Tyre/textures.meta", "guid: 2"),
        ("Assets/Models/parts/Tyre/Materials/Steel.mat", "a material"),
    ];
    for (file, text) in theirs {
        workshop.put(file, text);
    }
    workshop.put(
        "kit/parts/tyre/Tyre.kasset",
        TYRE.replace("0.6, 0.6, 0.2", "0.7, 0.7, 0.2"),
    );
    let said = workshop.exports_in_kit(&["parts/tyre/Tyre.kasset"], 0);
    assert_eq!(said["written"], true);
    workshop.put("kit/parts/tyre/Tyre.kasset", TYRE);
    ended(&workshop.run_from("kit", &["trust"]), 0);
    assert_eq!(workshop.all_in_kit(&[], 0)["counts"]["written"], 1);
    for (file, text) in theirs {
        assert_eq!(
            fs::read_to_string(workshop.at(file)).unwrap(),
            text,
            "{file}"
        );
    }

    // A model that is not of Kassets is left, and the export is refused.
    workshop.put("Assets/Models/parts/Rim/Rim.fbx", "theirs");
    let before = workshop.files();
    let output = workshop.run_from("kit", &["export", "parts/Rim.kasset"]);
    ended(&output, 2);
    assert!(text(&output.stderr).contains("no export of this project"));
    assert_eq!(workshop.files(), before);
}

#[test]
fn all_writes_the_others_when_one_was_changed() {
    let workshop = repository(&in_models("fbx"));
    workshop.exports_in_kit(&["parts/tyre/Tyre.kasset"], 0);
    workshop.exports_in_kit(&["parts/Rim.kasset"], 0);
    ended(&workshop.run_from("kit", &["trust"]), 0);
    workshop.put("kit/parts/tyre/Tyre.kasset", format!("{TYRE}\n-- more\n"));
    let rim = workshop.at("Assets/Models/parts/Rim/Rim.fbx");
    let rim_before = fs::read(&rim).unwrap();
    workshop.put("Assets/Models/parts/Tyre/Tyre.fbx", "changed by somebody");
    // Made again, the tyre would be the same: its file is what tells.
    workshop.put("kit/parts/Rim.kasset", RIM.replace("0.1)", "0.15)"));

    let all = workshop.all_in_kit(&[], 1);
    let exports = all["exports"].as_array().unwrap();
    let of = |file: &str| exports.iter().find(|it| it["file"] == file).unwrap();
    assert_eq!(
        of("../Assets/Models/parts/Rim/Rim.fbx")["written"],
        true,
        "{all}"
    );
    let tyre = of(TYRE_FBX);
    assert_eq!(tyre["written"], false, "{all}");
    let said = tyre["error"]["message"]
        .as_str()
        .or(tyre["problem"].as_str())
        .unwrap();
    assert!(said.contains("something else"), "{said}");
    assert_ne!(fs::read(&rim).unwrap(), rim_before);
    assert_eq!(
        fs::read(workshop.at("Assets/Models/parts/Tyre/Tyre.fbx")).unwrap(),
        b"changed by somebody"
    );
}

#[test]
fn a_part_that_goes_is_said() {
    let workshop = repository(&in_models("glb"));
    workshop.exports_in_kit(&["parts/tyre/Tyre.kasset"], 0);
    let file = "../Assets/Models/parts/Tyre/Tyre.glb";
    let (record, written) = workshop.record_in_kit(file);
    assert!(written.contains("\n  \"tyre/tread\",\n"), "{written}");

    let tread = "\t\tka.part('tread', { ka.box(0.6, 0.6, 0.2):paint(rubber) }),\n";
    assert!(TYRE.contains(tread));
    workshop.put("kit/parts/tyre/Tyre.kasset", TYRE.replace(tread, ""));
    let output = workshop.run_from("kit", &["export", "parts/tyre/Tyre.kasset", "--json"]);
    ended(&output, 0);
    assert_eq!(document(&output)["parts_gone"], json!(["tyre/tread"]));
    let said = text(&output.stderr);
    assert!(
        said.contains("tread") && said.contains("no longer"),
        "{said}"
    );

    // It is said by `--all` too, once.
    workshop.put("kit/parts/tyre/Tyre.kasset", TYRE);
    workshop.exports_in_kit(&["parts/tyre/Tyre.kasset"], 0);
    workshop.put("kit/parts/tyre/Tyre.kasset", TYRE.replace(tread, ""));
    ended(&workshop.run_from("kit", &["trust"]), 0);
    let output = workshop.run_from("kit", &["export", "--all"]);
    ended(&output, 0);
    assert_eq!(text(&output.stderr).matches("tread").count(), 1);
    let output = workshop.run_from("kit", &["export", "--all"]);
    assert!(!text(&output.stderr).contains("tread"));

    // A record without the names says nothing.
    workshop.put("kit/parts/tyre/Tyre.kasset", TYRE);
    workshop.exports_in_kit(&["parts/tyre/Tyre.kasset"], 0);
    let written = fs::read_to_string(&record).unwrap();
    let start = written.find("part_paths = [").unwrap();
    let end = start + written[start..].find("]\n").unwrap() + 2;
    fs::write(&record, format!("{}{}", &written[..start], &written[end..])).unwrap();
    workshop.put("kit/parts/tyre/Tyre.kasset", TYRE.replace(tread, ""));
    let output = workshop.run_from("kit", &["export", "parts/tyre/Tyre.kasset", "--json"]);
    ended(&output, 0);
    assert_eq!(document(&output)["parts_gone"], json!([]));
}

#[test]
fn two_models_of_one_path_are_refused() {
    let workshop = repository(&in_models("glb"));
    for (one, other) in [
        ("parts/rim.kasset", "parts/Rim.kasset"),
        ("parts/tyre.kasset", "parts/tyre/Tyre.kasset"),
        ("b\u{e9}ton.kasset", "be\u{301}ton/be\u{301}ton.kasset"),
    ] {
        workshop.put(&format!("kit/{one}"), RIM);
        if !workshop.at(&format!("kit/{other}")).exists() {
            workshop.put(&format!("kit/{other}"), RIM);
        }
        let before = workshop.files();
        for script in [one, other] {
            let output = workshop.run_from("kit", &["export", script]);
            ended(&output, 2);
            let said = text(&output.stderr);
            assert!(said.contains(one) && said.contains(other), "{said}");
            assert_eq!(workshop.files(), before);
        }
        fs::remove_file(workshop.at(&format!("kit/{one}"))).unwrap();
    }
}

#[test]
fn without_the_line_nothing_changes() {
    let workshop = Workshop::new();
    fs::create_dir(workshop.at(".git")).unwrap();
    let before = workshop.files();
    let output = workshop.run(&["export", "furniture/stool.kasset", "--json"]);
    ended(&output, 0);
    assert_eq!(document(&output)["file"], FILE);
    let after = workshop.files();
    let new: Vec<&PathBuf> = after
        .keys()
        .filter(|it| !before.contains_key(*it))
        .collect();
    assert_eq!(new.len(), 2, "the file and its record: {new:?}");
    assert!(after.contains_key(&workshop.at(FILE)));
    assert!(!workshop.at("models").exists());

    // A table without the line says the format alone.
    workshop.put("kassets.toml", "[export]\nformat = \"fbx\"\n");
    let output = workshop.run(&["export", "furniture/stool.kasset", "--json"]);
    ended(&output, 0);
    assert_eq!(document(&output)["file"], "furniture/stool.fbx");
}

/// A bench, with what an engine collides with, named by the rule of that engine, and the room it takes.
const BENCH: &str = "\
return ka.model({ version = 1, make = function()
	return ka.part('bench', {
		ka.box(1, 0.05, 0.3):move(0, 0.4, 0),
		ka.volume('col_seat', ka.box(1, 0.05, 0.3):move(0, 0.4, 0)),
		ka.volume('col_leg', ka.turned({ { 0.03, 0 }, { 0.03, 0.4 }, { 0, 0.4 } }):move(-0.45, 0, 0)),
		ka.volume('reach', 1.2, 0.6, 0.5):move(0, 0.3, 0),
	})
end })
";

/// The same with boxes alone, as before a volume could be another shape.
const BOXES: &str = "\
return ka.model({ version = 1, make = function()
	return ka.part('bench', {
		ka.box(1, 0.05, 0.3):move(0, 0.4, 0),
		ka.volume('col_seat', 1, 0.05, 0.3):move(0, 0.4, 0),
		ka.volume('reach', 1.2, 0.6, 0.5):move(0, 0.3, 0),
	})
end })
";

const MESHES: &str = "[export]\nvolumes = \"meshes\"\n";

/// The JSON of a GLB.
fn glb_json(bytes: &[u8]) -> Value {
    let length = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    serde_json::from_slice(&bytes[20..20 + length]).unwrap()
}

/// The nodes of a GLB, by their names.
fn nodes(json: &Value) -> BTreeMap<String, Value> {
    let nodes = json["nodes"].as_array().unwrap().iter();
    let named = nodes.map(|node| (node["name"].as_str().unwrap().to_owned(), node.clone()));
    named.collect()
}

#[test]
fn volumes_are_written_as_meshes_when_the_project_says_so() {
    let workshop = Workshop::new();
    workshop.put("furniture/bench.kasset", BENCH);
    let export = ["export", "furniture/bench.kasset", "--json"];
    ended(&workshop.run(&export), 0);
    let (_, record) = workshop.record("furniture/bench.glb");
    let before = fs::read(workshop.at("furniture/bench.glb")).unwrap();

    // The line makes the export out of date: what it writes is another file.
    workshop.put("kassets.toml", MESHES);
    workshop.assert_state("out_of_date", 1);
    let output = workshop.run(&export);
    ended(&output, 0);
    assert_eq!(document(&output)["lost"], json!([]));
    assert_ne!(workshop.record("furniture/bench.glb").1, record);
    let bytes = fs::read(workshop.at("furniture/bench.glb")).unwrap();
    assert_ne!(bytes, before);
    workshop.assert_state("up_to_date", 0);

    // Each one is a plain mesh under the part that holds it, with the name that the script gave it,
    // no material, and the mark that another tool passes over.
    let json = glb_json(&bytes);
    let nodes = nodes(&json);
    let meshes = json["meshes"].as_array().unwrap();
    assert_eq!(meshes.len(), 4, "the bench and its three volumes");
    let names: Vec<&String> = nodes.keys().collect();
    assert_eq!(names, ["bench", "col_leg", "col_seat", "reach"]);
    for name in ["col_seat", "col_leg", "reach"] {
        let node = &nodes[name];
        assert_eq!(node["extras"], json!({ "kassets_volume": true }), "{name}");
        let mesh = &meshes[node["mesh"].as_u64().unwrap() as usize];
        let primitives = mesh["primitives"].as_array().unwrap();
        assert!(
            primitives.iter().all(|it| it["material"].is_null()),
            "{name}"
        );
    }
    let children = nodes["bench"]["children"].as_array().unwrap();
    assert_eq!(children.len(), 3);

    // The same in an FBX: Kassets reads them as volumes again.
    let fbx = "furniture/bench.fbx";
    let output = workshop.run(&[&export[..], &["--to", fbx]].concat());
    ended(&output, 0);
    let bytes = fs::read(workshop.at(fbx)).unwrap();
    let has = |word: &str| bytes.windows(word.len()).any(|it| it == word.as_bytes());
    assert!(has("KassetsVolume") && has("col_seat") && has("col_leg"));
    let output = workshop.run(&["inspect", fbx, "--json"]);
    ended(&output, 0);
    let read = document(&output);
    let parts = read["parts"].as_array().unwrap();
    let carried = parts.iter().filter(|it| it["volume"].is_array());
    assert_eq!(carried.count(), 3, "{read}");
    assert_eq!(read["triangles"], json!(12));
}

#[test]
fn without_the_line_nothing_more_is_drawn_by_another_tool() {
    const NAMED: &str = "a volume that is not a box is written as its name alone: \
                         `volumes = \"meshes\"` in `[export]` writes it as a mesh";
    let workshop = Workshop::new();
    workshop.put("furniture/bench.kasset", BENCH);
    let export = ["export", "furniture/bench.kasset", "--json"];
    let output = workshop.run(&export);
    ended(&output, 0);
    // Said once, however many there are.
    assert_eq!(document(&output)["lost"], json!([NAMED]));
    assert_eq!(text(&output.stderr).matches(NAMED).count(), 1);
    let json = glb_json(&fs::read(workshop.at("furniture/bench.glb")).unwrap());
    let nodes = nodes(&json);
    // The bench alone is drawn: the box is a point with its sides, the others their names.
    assert_eq!(json["meshes"].as_array().unwrap().len(), 1);
    // Single numbers, as they always were.
    let sides = nodes["reach"]["extras"]["kassets_volume"]
        .as_array()
        .unwrap();
    let sides: Vec<f64> = sides.iter().map(|it| it.as_f64().unwrap()).collect();
    let wanted = [1.2, 0.6, 0.5];
    assert!(
        sides.len() == 3
            && sides
                .iter()
                .zip(wanted)
                .all(|(it, side)| (it - side).abs() < 1e-6),
        "{sides:?}"
    );
    for name in ["col_seat", "col_leg"] {
        let node = &nodes[name];
        assert!(node["mesh"].is_null() && node["extras"].is_null(), "{node}");
    }
    let fbx = "furniture/bench.fbx";
    let output = workshop.run(&[&export[..], &["--to", fbx]].concat());
    ended(&output, 0);
    assert_eq!(document(&output)["lost"], json!([NAMED]));
    let output = workshop.run(&["inspect", fbx, "--json"]);
    ended(&output, 0);
    let read = document(&output);
    assert_eq!(read["meshes"], json!(1), "{read}");
    // A model of boxes alone says nothing.
    workshop.put("furniture/boxes.kasset", BOXES);
    let output = workshop.run(&["export", "furniture/boxes.kasset", "--json"]);
    ended(&output, 0);
    assert_eq!(document(&output)["lost"], json!([]));

    // Its file and its record are those of a project that says nothing of the volumes: the line, which
    // is not there, is in neither.
    let written = |toml: &str| {
        let workshop = Workshop::new();
        workshop.put("kassets.toml", toml);
        workshop.put("furniture/boxes.kasset", BOXES);
        ended(&workshop.run(&["export", "furniture/boxes.kasset"]), 0);
        let file = fs::read(workshop.at("furniture/boxes.glb")).unwrap();
        (file, workshop.record("furniture/boxes.glb").1)
    };
    let (file, record) = written("");
    assert_eq!(
        written("[export]\nformat = \"glb\"\n"),
        (file.clone(), record)
    );
    assert_ne!(written(MESHES).0, file);
    let said = glb_json(&file);
    assert_eq!(said["meshes"].as_array().unwrap().len(), 1);
    let extras = said["nodes"].as_array().unwrap().iter();
    let extras = extras.filter(|it| !it["extras"].is_null());
    assert_eq!(
        extras.count(),
        2,
        "the two boxes, as points with their sides"
    );
}

#[test]
fn two_volumes_of_one_name_are_refused() {
    let workshop = Workshop::new();
    let twice = BENCH.replace("'col_leg'", "'col_seat'");
    workshop.put("furniture/bench.kasset", &twice);
    // Without the line, a name is a name, as for the parts.
    ended(&workshop.run(&["export", "furniture/bench.kasset"]), 0);
    workshop.put("kassets.toml", MESHES);
    let before = workshop.files();
    let output = workshop.run(&["export", "furniture/bench.kasset", "--json"]);
    ended(&output, 1);
    let error = &document(&output)["error"];
    assert_eq!(error["kind"], "not_written", "{error}");
    let said = error["message"].as_str().unwrap();
    assert!(
        said.contains("two volumes are named \"col_seat\" under \"bench\""),
        "{said}"
    );
    // On the line of the second.
    assert_eq!(error["line"], json!(5), "{error}");
    assert_eq!(workshop.files(), before, "nothing is written");
    // One under another part is no twin.
    let apart = BENCH.replace(
        "ka.volume('col_leg',",
        "ka.part('legs', { ka.volume('col_seat',",
    );
    let apart = apart.replace(":move(-0.45, 0, 0)),", ":move(-0.45, 0, 0)) }),");
    workshop.put("furniture/bench.kasset", apart);
    ended(&workshop.run(&["export", "furniture/bench.kasset"]), 0);

    // With `--all`, the others are written.
    let workshop = Workshop::new();
    workshop.put("furniture/bench.kasset", &twice);
    workshop.put("furniture/boxes.kasset", BOXES);
    ended(&workshop.run(&["export", "furniture/bench.kasset"]), 0);
    ended(&workshop.run(&["export", "furniture/boxes.kasset"]), 0);
    ended(&workshop.run(&["trust"]), 0);
    workshop.put("kassets.toml", MESHES);
    let bench = fs::read(workshop.at("furniture/bench.glb")).unwrap();
    let boxes = fs::read(workshop.at("furniture/boxes.glb")).unwrap();
    let output = workshop.run(&["export", "--all", "--json"]);
    ended(&output, 1);
    let all = document(&output);
    let exports = all["exports"].as_array().unwrap();
    let of = |file: &str| exports.iter().find(|it| it["file"] == file).unwrap();
    let refused = of("furniture/bench.glb");
    assert_eq!(refused["written"], false, "{all}");
    let said = refused["error"]["message"].as_str().unwrap_or_default();
    assert!(said.contains("two volumes are named \"col_seat\""), "{all}");
    assert_eq!(of("furniture/boxes.glb")["written"], true, "{all}");
    assert_eq!(fs::read(workshop.at("furniture/bench.glb")).unwrap(), bench);
    assert_ne!(fs::read(workshop.at("furniture/boxes.glb")).unwrap(), boxes);
}

#[test]
fn a_table_that_is_not_understood_writes_no_volume_again() {
    let workshop = Workshop::new();
    workshop.put("kassets.toml", MESHES);
    workshop.put("furniture/bench.kasset", BENCH);
    ended(&workshop.run(&["export", "furniture/bench.kasset"]), 0);
    ended(&workshop.run(&["trust"]), 0);
    // A mistake in the table: the exports are not out of date for it, and none is written again.
    workshop.put("kassets.toml", "[export]\nvolumes = \"mesh\"\n");
    let before = workshop.files();
    let output = workshop.run(&["export", "--all", "--json"]);
    ended(&output, 3);
    let all = document(&output);
    let export = &all["exports"][0];
    assert_eq!(export["state"], "unknown", "{all}");
    assert_eq!(export["written"], false, "{all}");
    let problem = export["problem"].as_str().unwrap_or_default();
    assert!(
        problem.contains("kassets.toml") && problem.contains("line 2"),
        "{all}"
    );
    assert_eq!(workshop.files(), before, "nothing is written");

    // Asked for one file, a model with volumes is refused, as they would be points; one without is
    // written.
    let output = workshop.run(&["export", "furniture/bench.kasset", "--to", "elsewhere.glb"]);
    ended(&output, 3);
    let said = text(&output.stderr);
    assert!(
        said.contains("kassets.toml") && said.contains("line 2"),
        "{said}"
    );
    assert_eq!(workshop.files(), before, "nothing is written");
    let output = workshop.run(&["export", "furniture/stool.kasset", "--to", "stool.glb"]);
    ended(&output, 0);
    assert!(workshop.at("stool.glb").is_file());
}

/// A picture of four pixels, half seen through.
fn seen_through() -> Vec<u8> {
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(4, 4, image::Rgba([200, 40, 40, 128]))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    png.into_inner()
}

#[test]
fn an_export_speaks_of_a_sign_only_when_one_is_laid() {
    let workshop = Workshop::new();
    workshop.put("furniture/glassy.png", seen_through());
    // A file whose colour is read on its second set of coordinates, from a picture with alpha: what
    // a sign gives, but no script laid it.
    let more = json!({
        "meshes": [{"primitives": [{
            "attributes": {"POSITION": 0, "TEXCOORD_0": 1, "TEXCOORD_1": 1},
            "material": 0,
        }]}],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3"},
            {"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC2"},
        ],
        "materials": [{"pbrMetallicRoughness": {"baseColorTexture": {"index": 0, "texCoord": 1}}}],
        "textures": [{"source": 0}],
        "images": [{"uri": "glassy.png"}],
    });
    let placed = common::gltf(json!([{"name": "thing", "mesh": 0}]), more);
    workshop.put("furniture/thing.gltf", placed);
    workshop.put("furniture/room.kasset", room_of("thing.gltf"));
    let output = workshop.run(&["export", "furniture/room.kasset", "--json"]);
    ended(&output, 0);
    assert_eq!(document(&output)["lost"], json!([]));

    let signed = "return ka.model({ version = 1, make = function()
	local plate = ka.box(0.4, 0.3, 0.02):sign('./glassy.png', { 0, 0, 0.01 }, { 0, 0, 1 }, 0.2)
	return ka.part('plate', { plate })
end })";
    workshop.put("furniture/plate.kasset", signed);
    let output = workshop.run(&["export", "furniture/plate.kasset", "--json"]);
    ended(&output, 0);
    let lost = document(&output)["lost"].clone();
    let lost = lost.as_array().unwrap();
    assert!(
        lost.iter().any(|it| it.as_str().unwrap().contains(":sign")),
        "{lost:?}"
    );
}
