//! `ka search`, through the real binary, on folders written here.

// The helpers about the content of a model are of no use here: none is opened.
#[allow(dead_code)]
mod common;

use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use kassets_core::facts::Size;
use kassets_core::made_of::{ModelKind, Placed};
use kassets_core::{Folder, Sources};
use kassets_render::thumbnails::{Cache, HEIGHT, Made, Maker, Thumbnail, Thumbnails, WIDTH};
use kassets_render::{Filter, Picture};
use serde_json::json;
use tempfile::TempDir;

use common::{command, document, run, text};

/// Empty files: no model is opened.
fn folder<S: AsRef<Path>>(names: &[S]) -> TempDir {
    let folder = TempDir::new().unwrap();
    for name in names {
        let path = folder.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "").unwrap();
    }
    folder
}

#[test]
fn accents_and_case_do_not_matter() {
    let folder = folder(&["a/\u{e9}l\u{e9}phant.glb", "b/E\u{301}LE\u{301}PHANT.fbx"]);
    let output = run(folder.path(), &["search", "Elephant"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        text(&output.stdout),
        "a/\u{e9}l\u{e9}phant.glb\nb/E\u{301}LE\u{301}PHANT.fbx\n"
    );
}

#[test]
fn every_word_is_found_in_the_name_or_the_folders() {
    let folder = folder(&[
        "OfficeChair_02.fbx",
        "props/office/chair.glb",
        "props/office/desk.glb",
        "props/office/chair.png",
    ]);
    let elsewhere = TempDir::new().unwrap();
    let args = [
        OsStr::new("search"),
        OsStr::new("office"),
        OsStr::new("chair"),
        OsStr::new("--folder"),
        folder.path().as_os_str(),
    ];
    let output = run(elsewhere.path(), &args);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        text(&output.stdout),
        "OfficeChair_02.fbx\nprops/office/chair.glb\n"
    );
    assert!(output.stderr.is_empty(), "{}", text(&output.stderr));

    let output = run(folder.path(), &["search", "office chair", "--json"]);
    let expected = json!({
        "version": 1,
        "error": null,
        "models": ["OfficeChair_02.fbx", "props/office/chair.glb"],
        "files": [],
        "exports": [],
        "complete": true,
        "places": {},
        "kinds": {},
        "standalone": [],
    });
    assert_eq!(document(&output), expected);
}

#[test]
fn the_search_finds_a_script() {
    let folder = TempDir::new().unwrap();
    fs::create_dir(folder.path().join("seats")).unwrap();
    // It would never end, were it run.
    let script = "while true do end\nreturn ka.model({})";
    fs::write(folder.path().join("seats/chair.kasset"), script).unwrap();
    let output = run(folder.path(), &["search", "chair"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(text(&output.stdout), "seats/chair.kasset\n");
    assert!(output.stderr.is_empty(), "{}", text(&output.stderr));
    let output = run(folder.path(), &["search", "seats", "--json"]);
    let expected = json!({
        "version": 1,
        "error": null,
        "models": ["seats/chair.kasset"],
        "files": [],
        "exports": [],
        "complete": true,
        "places": {},
        "kinds": {},
        "standalone": [],
    });
    assert_eq!(document(&output), expected);
}

#[test]
fn a_search_finds_the_models_before_the_files() {
    let folder = folder(&["a/chair.glb", "props/chair.fbx", "props/desk.glb"]);
    let script = "local ka = require('@ka')\nreturn ka.model({})";
    fs::create_dir(folder.path().join("seats")).unwrap();
    fs::write(folder.path().join("seats/chair.kasset"), script).unwrap();
    // A helper is not found.
    fs::write(folder.path().join("chair_sizes.luau"), "return 2").unwrap();
    let output = run(folder.path(), &["search", "chair"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        text(&output.stdout),
        "seats/chair.kasset\na/chair.glb\nprops/chair.fbx\n"
    );

    let output = run(folder.path(), &["search", "chair", "--json"]);
    let said = document(&output);
    assert_eq!(said["models"], json!(["seats/chair.kasset"]));
    assert_eq!(said["files"], json!(["a/chair.glb", "props/chair.fbx"]));
    // Without a script that is found, the files are files all the same.
    let output = run(folder.path(), &["search", "desk", "--json"]);
    let said = document(&output);
    assert_eq!(said["models"], json!([]));
    assert_eq!(said["files"], json!(["props/desk.glb"]));
}

#[test]
fn nothing_found_is_not_an_error() {
    let folder = folder(&["chair.glb"]);
    let output = run(folder.path(), &["search", "table"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stdout.is_empty());
    assert_eq!(text(&output.stderr), "note: no model is found\n");

    let output = run(folder.path(), &["search", "table", "--json"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(document(&output)["models"], json!([]));
}

#[test]
fn an_empty_search_is_a_wrong_command() {
    let folder = folder(&["chair.glb"]);
    for args in [&["search"][..], &["search", ""], &["search", "_", "-"]] {
        let output = run(folder.path(), args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
    }
}

#[test]
fn a_folder_that_is_not_there_cannot_be_read() {
    let folder = folder(&["chair.glb"]);
    for missing in ["gone", "chair.glb"] {
        let output = run(folder.path(), &["search", "chair", "--folder", missing]);
        assert_eq!(output.status.code(), Some(3), "{missing}");
        assert!(output.stdout.is_empty(), "{missing}");
    }
}

#[test]
fn a_name_is_written_as_it_is_on_disk() {
    let folder = folder(&[
        OsStr::from_bytes(b"chair_\xff.glb"),
        OsStr::new("chair\ntwo.glb"),
    ]);
    let output = run(folder.path(), &["search", "chair"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(output.stdout, b"chair_\xff.glb\n");
    let said = text(&output.stderr);
    assert!(said.contains("line break"), "{said}");
}

#[test]
fn a_closed_pipe_is_not_an_error() {
    let names: Vec<String> = (0..3000).map(|i| format!("chair_{i:0>60}.glb")).collect();
    let folder = folder(&names);
    let home = TempDir::new().unwrap();
    let binary = Path::new(env!("CARGO_BIN_EXE_kassets"));
    let mut child = command(binary, folder.path(), &home)
        .args(["search", "chair"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty(), "{}", text(&output.stderr));
}

/// Says that each script is an assembly that places four wheels, and that the trolley is of use alone, as
/// the window would have read it, without running it.
struct Wheels;

impl Maker for Wheels {
    fn make(&mut self, _: &Folder, path: &Path, _: Filter, _: &dyn Fn() -> bool) -> Made {
        let picture = Picture {
            width: WIDTH,
            height: HEIGHT,
            rgba: vec![128; (WIDTH * HEIGHT * 4) as usize],
        };
        let wheel = Placed {
            path: Some(PathBuf::from("parts/wheel.kasset")),
            name: "wheel".into(),
            times: 4,
        };
        let sources = Sources {
            placed: vec![wheel],
            kind: Some(ModelKind::Assembly),
            standalone: path.ends_with("trolley.kasset"),
            ..Sources::default()
        };
        let size = Size {
            width: 1.0,
            depth: 1.0,
            height: 1.0,
        };
        Made::Right(Thumbnail::Picture(Arc::new(picture)), Some(size), sources)
    }
}

/// Keeps the thumbnail of `script` in the cache of `home`, as the window does.
fn kept(root: &Path, script: &str, home: &TempDir) {
    let folder = Folder::open(root).unwrap();
    let cache = Cache::folder(Some(home.path().as_os_str()), None).unwrap();
    let reader = Cache::new(cache.clone(), 1 << 30, SystemTime::now);
    let cache = Cache::new(cache, 1 << 30, SystemTime::now);
    let thumbnails = Thumbnails::with_maker(Some(cache), 96 << 20, Wheels, || {}).unwrap();
    thumbnails.open(&folder);
    let path = folder.root().join(script);
    thumbnails.in_sight(std::slice::from_ref(&path));
    let start = Instant::now();
    while reader.placed(&folder, &path).is_none() {
        assert!(start.elapsed() < Duration::from_secs(30), "never kept");
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_search_finds_an_assembly_by_what_it_places() {
    let folder = TempDir::new().unwrap();
    let script = "local ka = require('@ka')\nreturn ka.model({})";
    fs::create_dir(folder.path().join("parts")).unwrap();
    fs::write(folder.path().join("parts/wheel.kasset"), script).unwrap();
    fs::write(folder.path().join("trolley.kasset"), script).unwrap();
    let home = TempDir::new().unwrap();
    let binary = Path::new(env!("CARGO_BIN_EXE_kassets"));
    let search = |args: &[&str]| {
        let output = command(binary, folder.path(), &home).args(args).output();
        output.expect("kassets starts")
    };
    // Not read yet: only found by its name.
    let output = search(&["search", "wheel"]);
    assert_eq!(text(&output.stdout), "parts/wheel.kasset\n");

    kept(folder.path(), "trolley.kasset", &home);
    let output = search(&["search", "wheel"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(text(&output.stdout), "parts/wheel.kasset\ntrolley.kasset\n");
    let said = text(&output.stderr);
    assert!(
        said.contains("trolley.kasset") && said.contains("places wheel \u{d7}4"),
        "{said}"
    );
    let output = search(&["search", "wheel", "--json"]);
    let said = document(&output);
    assert_eq!(
        said["models"],
        json!(["parts/wheel.kasset", "trolley.kasset"])
    );
    let places =
        json!({"trolley.kasset": [{"path": "parts/wheel.kasset", "name": "wheel", "times": 4}]});
    assert_eq!(said["places"], places);
    assert_eq!(said["kinds"], json!({"trolley.kasset": "assembly"}));

    // Once the script changed, what was kept is no longer what it places.
    let script = "local ka = require('@ka')\nreturn ka.model({ name = 'trolley' })";
    fs::write(folder.path().join("trolley.kasset"), script).unwrap();
    let output = search(&["search", "wheel"]);
    assert_eq!(text(&output.stdout), "parts/wheel.kasset\n");
}

#[test]
fn inspect_and_search_say_what_is_standalone() {
    let folder = TempDir::new().unwrap();
    let write = |name: &str, text: &str| {
        let path = folder.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    };
    let script = |said: &str| {
        format!(
            "return ka.model({{ version = 1,{said} make = function()\n\
             return ka.part('thing', {{ ka.box(1, 1, 1) }}) end }})\n"
        )
    };
    write("trolley.kasset", &script(" standalone = true,"));
    write("parts/wheel.kasset", &script(""));
    write("kassets.toml", "");
    write(
        "kassets/variants/red.toml",
        "version = 1\nname = \"Red\"\nmodel = \"trolley.kasset\"\n\n\
         [[change]]\non = { object = \"thing\" }\ntint = \"#c01010\"\n",
    );

    // A variant says what its model says.
    let asked: [(&[&str], bool); 3] = [
        (&["trolley.kasset"], true),
        (&["trolley.kasset", "--variant", "Red"], true),
        (&["parts/wheel.kasset"], false),
    ];
    for (args, standalone) in asked {
        let output = run(folder.path(), &[&["inspect"][..], args].concat());
        let said = text(&output.stdout);
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        let line = "standalone as its script says";
        assert_eq!(said.lines().any(|it| it == line), standalone, "{said}");
        let output = run(folder.path(), &[&["inspect", "--json"][..], args].concat());
        assert_eq!(document(&output)["standalone"], json!(standalone));
    }

    let home = TempDir::new().unwrap();
    let binary = Path::new(env!("CARGO_BIN_EXE_kassets"));
    let search = |args: &[&str]| {
        let output = command(binary, folder.path(), &home).args(args).output();
        output.expect("kassets starts")
    };
    // Not known yet.
    let found = document(&search(&["search", "trolley", "--json"]));
    assert_eq!(found["standalone"], json!([]));
    kept(folder.path(), "trolley.kasset", &home);
    kept(folder.path(), "parts/wheel.kasset", &home);
    let found = document(&search(&["search", "wheel", "--json"]));
    assert_eq!(
        found["models"],
        json!(["parts/wheel.kasset", "trolley.kasset"])
    );
    assert_eq!(found["standalone"], json!(["trolley.kasset"]));
    let said = text(&search(&["search", "wheel"]).stderr);
    let alone: Vec<_> = said
        .lines()
        .filter(|line| line.contains("of use alone"))
        .collect();
    assert_eq!(alone.len(), 1, "{said}");
    assert!(alone[0].contains("trolley.kasset"), "{said}");
}
