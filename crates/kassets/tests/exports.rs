//! `ka export` through the real binary: the files it writes, their records, and what is out of date.

// The models written by hand are of no use here: a script makes them.
#[allow(dead_code)]
mod common;

use std::collections::BTreeMap;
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
local feet = require('./feet')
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
local feet = require('../parts/feet')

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
        workshop.put("furniture/stool.luau", STOOL);
        workshop.put("furniture/feet.luau", FEET);
        workshop.put("furniture/textures/oak.png", picture([150, 100, 50]));
        workshop
    }

    /// One whose stool is exported, and whose scripts may run.
    fn exported() -> Self {
        let workshop = Self::new();
        ended(&workshop.run(&["export", "furniture/stool.luau"]), 0);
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
        let stool = folder.root().join("furniture/stool.luau");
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
    let output = workshop.run(&["export", "furniture/stool.luau"]);
    ended(&output, 0);
    assert_eq!(text(&output.stderr), "");
    let (path, record) = workshop.record(FILE);
    let said = format!("{FILE}: written, {path} says it\n");
    assert_eq!(text(&output.stdout), said);
    println!("{record}");
    for line in [
        "version = 1\n",
        "file = \"furniture/stool.glb\"\n",
        "script = \"furniture/stool.luau\"\n",
        "detail = \"fine\"\n",
        "\n  \"furniture/feet.luau\",\n  \"furniture/stool.luau\",\n  \
         \"furniture/textures/oak.png\",\n",
    ] {
        assert!(record.contains(line), "{line}");
    }
    assert!(!record.contains("variant") && !record.contains("[settings]"));
    assert_eq!(workshop.width(FILE), 0.4);
    let before = workshop.files();
    let again = workshop.run(&["export", "furniture/stool.luau", "--json"]);
    ended(&again, 0);
    assert_eq!(document(&again)["written"], false);
    assert_eq!(workshop.files(), before);

    // With a variant and settings, elsewhere in the project.
    workshop.keep("Meeting room", &blue(0.5));
    let args = ["export", "furniture/stool.luau", "--variant"];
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
    let asked = ["furniture/stool.luau", "--variant", "Meeting room"];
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
    ended(&workshop.run(&["export", "furniture/stool.luau"]), 0);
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
    for changed in ["furniture/stool.luau", "furniture/feet.luau"] {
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
    let args = ["export", "furniture/stool.luau", "--variant", "Blue"];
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
        "version = 1\nname = \"Feet\"\nmodel = \"furniture/feet.luau\"\n\n\
         [[change]]\non = \"model\"\ntint = \"{colour}\"\n"
    )
}

/// A script that places a variant of another one, once it is exported.
fn placed() -> Workshop {
    let workshop = Workshop::new();
    let room = "\
local feet = require('./feet')
return ka.model({ version = 1, make = function()
	return ka.part('room', { feet:make({}, { variant = 'feet-1a2b' }) })
end })
";
    workshop.put("furniture/room.luau", room);
    workshop.put("kassets/variants/feet-1a2b.toml", feet("#aa0000"));
    ended(&workshop.run(&["export", "furniture/room.luau"]), 0);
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
    let script = inspect("furniture/room.luau");
    let variants = script["sources"].as_array().unwrap().iter();
    let variants: Vec<&Value> = variants.map(|it| &it["variant"]).collect();
    assert_eq!(variants, [&Value::Null, &json!("feet-1a2b")]);
    let output = workshop.run(&["inspect", "furniture/room.luau"]);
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
    workshop.put("furniture/room.luau", room_of("stool.glb"));
    let output = workshop.run(&["inspect", "furniture/room.luau"]);
    assert_ne!(output.status.code(), Some(0));
    let what = "furniture/stool.glb is an export of furniture/stool.luau: ask for it with require(\"./stool\")";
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
    workshop.put("furniture/room.luau", room_of("bench.glb"));
    ended(&workshop.run(&["export", "furniture/room.luau"]), 0);
    ended(&workshop.run(&["trust"]), 0);
    let (_, record) = workshop.record("furniture/room.glb");
    assert!(record.contains("\"furniture/bench.glb\""), "{record}");
    let output = workshop.run(&["inspect", "furniture/room.luau", "--json"]);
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
    workshop.put("furniture/room.luau", room_of("bench.glb"));
    ended(&workshop.run(&["export", "furniture/room.luau"]), 0);
    ended(&workshop.run(&["trust"]), 0);
    workshop.assert_state("up_to_date", 0);
    // Another line of the project changes nothing of it.
    workshop.put("kassets.toml", "[limits]\ntriangles = 1000000\n");
    workshop.assert_state("up_to_date", 0);
    let scaled = "[scale]\n\"furniture/bench.glb\" = 2\n\n[limits]\ntriangles = 1000000\n";
    workshop.put("kassets.toml", scaled);
    workshop.assert_state("out_of_date", 1);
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
    workshop.put("furniture/stool.luau", wide);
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

#[test]
fn all_writes_again_what_is_out_of_date() {
    let workshop = Workshop::exported();
    workshop.keep("Blue", &blue(0.5));
    let stool = ["export", "furniture/stool.luau"];
    ended(
        &workshop.run(&[&stool[..], &["--variant", "Blue"]].concat()),
        0,
    );
    let own = ["--set", "width=0.35", "--to", "narrow.glb"];
    ended(&workshop.run(&[&stool[..], &own].concat()), 0);
    workshop.put("other.luau", FEET);
    ended(&workshop.run(&["export", "other.luau"]), 0);

    let deeper = STOOL.replace("0.04, 0.3", "0.04, 0.32");
    workshop.put("furniture/stool.luau", deeper);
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
    workshop.put("other.luau", "error('no more')");
    let wider = STOOL.replace("0.04, 0.3", "0.04, 0.33");
    workshop.put("furniture/stool.luau", wider);
    let output = workshop.run(&["export", "--all"]);
    ended(&output, 1);
    let said = text(&output.stdout);
    assert!(said.contains("error: other.glb: other.luau:1: "), "{said}");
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
    let stool = ["export", "furniture/stool.luau"];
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
        &["export", "furniture/feet.luau", "--to", FILE][..],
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
    workshop.put("furniture/feet.luau", format!("{FEET}\n-- more\n"));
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
    workshop.put("furniture/feet.luau", format!("{FEET}\n-- more\n"));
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
    workshop.put("furniture/feet.luau", format!("{FEET}\n-- more\n"));
    let before = workshop.files();
    let output = workshop.run(&["export", "--all"]);
    ended(&output, 1);
    let said = text(&output.stdout);
    assert!(said.contains("out of date: furniture/stool.glb\nnot run: 1 script"));
    assert!(said.contains("is not trusted"), "{said}");
    let output = workshop.run(&["export", "--all", "--json"]);
    ended(&output, 1);
    let not_run = &document(&output)["scripts_not_run"];
    assert_eq!(not_run["scripts"], json!(["furniture/stool.luau"]));
    assert_eq!(workshop.files(), before);
    assert_eq!(workshop.all(&["--trust"], 0)["written"], true);
    // It was for that time only.
    workshop.put("furniture/feet.luau", FEET);
    ended(&workshop.run(&["export", "--all"]), 1);
}

#[test]
fn an_export_out_of_the_project_has_no_record() {
    let workshop = Workshop::new();
    let outside = TempDir::new().unwrap();
    let to = outside.path().join("stool.glb");
    let args = [
        "export",
        "furniture/stool.luau",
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
    workshop.put("broken.luau", "error('it runs')\nreturn ka.model({})");
    fs::copy(demo().join("chair.glb"), workshop.at("chair.glb")).unwrap();
    let before = workshop.files();
    for (args, code, what) in [
        (&["broken.luau", "--to", "a.fbx"][..], 1, "it runs"),
        (&["broken.luau", "--to", "a.obj"], 2, "only GLB and FBX"),
        (&["broken.luau", "--to", "nowhere/a.glb"], 3, "nowhere"),
        (&["broken.luau", "--variant", "None"], 2, "no variant"),
        (&["chair.glb"], 2, "only the model of a script"),
        (&["broken.luau", "--all"], 2, "cannot be used with"),
        (&["broken.luau", "--check"], 2, "cannot be used with"),
        (&["--check"], 2, "--all"),
        (&["--all", "--set", "a=1"], 2, "cannot be used with"),
        (&[], 2, "required"),
        (&["broken.luau"], 1, "it runs"),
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
    let script = fs::canonicalize(workshop.at("furniture/stool.luau")).unwrap();
    let state = workshop.home.path().join("kassets/state.toml");
    let text = Text {
        script: script.clone(),
        model: script,
        base: number_of(STOOL),
        text: STOOL.replace("0.4,", "0.6,").into(),
    };
    Unsaved::beside(&state).keep(&text).unwrap();
    assert!(state.with_file_name("texts").is_dir());

    workshop.assert_state("up_to_date", 0);
    let before = workshop.files();
    workshop.all(&[], 0);
    ended(&workshop.run(&["export", "furniture/stool.luau"]), 0);
    assert_eq!(workshop.files(), before);
}

#[test]
fn the_first_export_of_a_repository_goes_to_its_root() {
    // The `.git` of a worktree, or of a submodule, is a file.
    for is_file in [false, true] {
        for (from, script) in [("", "furniture/stool.luau"), ("furniture", "stool.luau")] {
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
    workshop.put("furniture/high.luau", HIGH_STOOL);
    workshop.put("parts/feet.luau", FEET);
    let before = workshop.files();
    assert_eq!(workshop.trusts_from("furniture"), workshop.real(""));
    ended(&workshop.run(&["inspect", "furniture/high.luau"]), 0);
    assert_eq!(workshop.files(), before);
}

#[test]
fn a_script_without_a_repository_is_as_before() {
    let workshop = Workshop::bare();
    workshop.put("furniture/high.luau", HIGH_STOOL);
    workshop.put("parts/feet.luau", FEET);
    let furniture = workshop.real("furniture");
    assert_eq!(workshop.trusts_from("furniture"), furniture);
    // What is above its folder is not read.
    ended(&workshop.run(&["export", "furniture/high.luau"]), 1);
    assert_eq!(
        workshop.exports_from("", &["furniture/stool.luau"]),
        (furniture, "stool.glb".to_owned())
    );
    assert!(workshop.at("furniture/kassets/exports").is_dir());
    assert!(!workshop.at("kassets").exists());
}

#[test]
fn the_folder_that_is_given_is_the_project() {
    let workshop = Workshop::bare();
    fs::create_dir(workshop.at(".git")).unwrap();
    workshop.put("furniture/high.luau", HIGH_STOOL);
    workshop.put("parts/feet.luau", FEET);
    let given = ["--folder", "furniture"];
    let run = |args: &[&str]| workshop.run(&[args, &given].concat());
    // Nothing around it is read, by any of the commands that run a script.
    for verb in ["inspect", "validate", "export"] {
        let output = run(&[verb, "furniture/high.luau"]);
        ended(&output, 1);
        assert!(!workshop.at("furniture/kassets").exists());
    }
    assert_eq!(
        workshop.exports_from("", &["furniture/stool.luau", "--folder", "furniture"]),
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
    let first = workshop.exports_from("", &["furniture/stool.luau"]);
    fs::create_dir(workshop.at(".git")).unwrap();
    let before = workshop.files();
    assert_eq!(workshop.exports_from("", &["furniture/stool.luau"]), first);
    assert_eq!(workshop.trusts_from("furniture"), first.0);
    assert_eq!(workshop.files(), before);
}

#[test]
fn an_fbx_is_exported_with_its_pictures_beside() {
    const FBX: &str = "furniture/stool.fbx";
    let workshop = Workshop::new();
    ended(&workshop.run(&["trust"]), 0);
    let args = ["export", "furniture/stool.luau", "--to", FBX];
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
        "furniture/stool.luau",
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
    let export = json!([{"file": FILE, "script": "furniture/stool.luau"}]);
    let files = json!(["furniture/stool_of_another.glb"]);
    let found = document(&workshop.run(&["search", "stool", "--json"]));
    assert_eq!(found["models"], json!(["furniture/stool.luau"]));
    assert_eq!((&found["files"], &found["exports"]), (&files, &export));
    let listed = document(&workshop.run(&["categories", "--json"]));
    let models = json!(["furniture/feet.luau", "furniture/stool.luau"]);
    assert_eq!(listed["categories"][0]["models"], models);
    assert_eq!((&listed["files"], &listed["exports"]), (&files, &export));

    // The paths are of what is worked on; the export is said beside them.
    let found = workshop.run(&["search", "stool"]);
    let paths = "furniture/stool.luau\nfurniture/stool_of_another.glb\n";
    assert_eq!(text(&found.stdout), paths);
    let said = "note: furniture/stool.glb: an export of furniture/stool.luau\n";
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
    workshop.put("furniture/stool.luau", both);
    let export = ["export", "furniture/stool.luau", "--json"];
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
    workshop.put("furniture/stool.luau", labelled_feet());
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
        let inspect = ["inspect", "furniture/stool.luau", "--json"];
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
    workshop.put("furniture/stool.luau", labelled_feet());
    workshop.assert_state("out_of_date", 1);
    let output = workshop.run(&["export", "--all"]);
    ended(&output, 0);
    assert_eq!(text(&output.stderr).matches(NO_LABEL).count(), 1);
    assert!(fs::read(workshop.at(FILE)).unwrap() == before);
    workshop.assert_state("up_to_date", 0);
}
