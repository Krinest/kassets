//! A file that a script places.

mod common;

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::time::Instant;

use kassets_core::changes::{Changes, Places, Tint};
use kassets_core::{project, read_model};
use kassets_script::{Asked, Made, ScriptErrorKind};

use common::{Project, assert_error};

/// A stool of a seat and four legs, under one root, `stool`: its materials are `wood - seat` and `wood`.
const STOOL: &[u8] =
    include_bytes!("../../kassets-core/tests/projects/0.5.0/project/furniture/stool-low.glb");

/// A room with what is written, and the stool beside it.
fn room(things: &str) -> Project {
    let room = format!(
        "local stool = ka.file('./stool.glb')
return ka.model({{ version = 1, make = function()
	return ka.part('room', {{ {things} }})
end }})"
    );
    let project = Project::new(&[("room.luau", &room)]);
    project.write("stool.glb", STOOL);
    project
}

#[track_caller]
fn made(project: &Project) -> Made {
    let made = project.model("room.luau");
    made.unwrap_or_else(|error| panic!("{error}"))
}

#[test]
fn a_file_is_an_occurrence() {
    let project = room(
        "stool:make():named('stool_door'),
		stool:make():move(1, 0, 0):named('stool_window')",
    );
    let (made, files) = project.model_with("room.luau", &Asked::default());
    let made = made.unwrap_or_else(|error| panic!("{error}"));
    let model = &made.reading.model;
    // Its parts keep their paths, under the name that it is given.
    let door = model.part_at("room/stool_door/seat").expect("the seat");
    let window = model.part_at("room/stool_window/seat").expect("the seat");
    assert!(model.part_at("room/stool_door/leg_4").is_some());
    // Placed twice, and made once.
    assert!(model.parts[door].mesh.is_some());
    assert_eq!(model.parts[door].mesh, model.parts[window].mesh);
    for leg in ["leg_1", "leg_2", "leg_3", "leg_4"] {
        let [door, window] = ["door", "window"].map(|it| {
            let leg = model.part_at(&format!("room/stool_{it}/{leg}")).unwrap();
            model.parts[leg].mesh
        });
        assert!(door.is_some() && door == window, "{leg}");
    }
    let materials = model.materials.iter().map(|it| it.name.as_str());
    let materials: BTreeSet<&str> = materials.collect();
    assert_eq!(
        materials,
        BTreeSet::from(["wood (stool)", "wood - seat (stool)"])
    );

    let root = project.folder().root().to_owned();
    assert_eq!(files.models, [root.join("stool.glb")]);
    let sources = &made.made_of.sources;
    assert_eq!(sources.len(), 2, "{sources:?}");
    assert_eq!(sources[0].file, None);
    assert_eq!(sources[1].file.as_deref(), Some(&*root.join("stool.glb")));
    // The model that ka.file gives stays in its script.
    assert_eq!(&*sources[1].script, root.join("room.luau"));
    assert_eq!(sources[1].line, Some(1));
    let occurrences = made.made_of.parts.iter().flatten();
    let occurrences = occurrences.filter(|it| it.first() == Some(&1));
    assert_eq!(occurrences.count(), 2);
}

#[test]
fn a_file_keeps_its_corrected_size() {
    let project = room("stool:make()");
    project.write("kassets.toml", b"[scale]\n\"stool.glb\" = 2\n");
    let folder = project.folder();
    let path = folder.root().join("stool.glb");
    let alone = read_model(&folder, &path, &kassets_core::Limits::default()).unwrap();
    let written = alone.model.bounds().unwrap();
    let (alone, correction) = alone.corrected(project::size_of(&folder, &path));
    assert!(correction.is_some());
    let corrected = alone.model.bounds().unwrap();
    assert!((corrected.max.y - 2.0 * written.max.y).abs() < 1e-5);

    let made = made(&project);
    let placed = made.reading.model.bounds().unwrap();
    for (placed, corrected) in [(placed.min, corrected.min), (placed.max, corrected.max)] {
        assert!(placed.distance(corrected) < 1e-5, "{placed} {corrected}");
    }
}

#[test]
fn a_file_has_no_settings() {
    for given in ["{ width = 1 }", "{ detail = 'light' }"] {
        let project = room(&format!("stool:make({given})"));
        let error = project.model("room.luau").unwrap_err();
        let what = "stool.glb is a file: it has no settings";
        assert_error(&error, ScriptErrorKind::Failed, Some(3), what);
    }
    // Nothing to give is nothing.
    let project = room("stool:make({}):named('stool_door')");
    assert!(
        made(&project)
            .reading
            .model
            .part_at("room/stool_door/seat")
            .is_some()
    );
}

#[test]
fn a_file_wears_its_variant() {
    let project = room("stool:make({}, { variant = 'red-1a2b' })");
    let variant = "version = 1\nname = \"Red\"\nmodel = \"stool.glb\"\n\n\
                   [[change]]\non = { object = \"stool/seat\" }\ntint = \"#aa0000\"\n";
    project.write("kassets/variants/red-1a2b.toml", variant.as_bytes());
    let made = made(&project);
    let model = &made.reading.model;
    let seat = model.part_at("room/stool/seat").unwrap();
    let places = Places::of(model);
    let looks = places.looks(&Changes::default());
    let pieces = places.pieces().filter(|it| it.part == seat);
    let tints: Vec<_> = pieces.map(|piece| looks.of(piece).tint).collect();
    assert_eq!(tints, [Some(Tint([170, 0, 0]))]);
    let sources = &made.made_of.sources;
    assert_eq!(sources[1].variant.as_deref(), Some("red-1a2b"));
}

#[test]
fn an_unknown_file_names_the_near_one() {
    let project = room("ka.file('./stol.glb'):make()");
    let error = project.model("room.luau").unwrap_err();
    assert_error(
        &error,
        ScriptErrorKind::Unreadable,
        Some(3),
        "\"stool.glb\"?",
    );
}

#[test]
fn a_file_out_of_the_project_or_of_another_kind_is_not_read() {
    let project = room("ka.file('../stool.glb'):make()");
    project.write("../stool.glb", STOOL);
    let error = project.model("room.luau").unwrap_err();
    assert_eq!(error.kind, ScriptErrorKind::Unreadable, "{error:?}");
    let root = project.around.path().to_string_lossy().into_owned();
    assert!(!error.what.contains(&root), "{error:?}");

    let project = room("ka.file('./room.luau'):make()");
    let error = project.model("room.luau").unwrap_err();
    let what = "ka.file reads a .glb, .gltf or .fbx file: a script is asked for with require";
    assert_error(&error, ScriptErrorKind::Failed, Some(3), what);
}

#[test]
fn a_file_counts_in_the_triangles_of_the_run() {
    let mut project = room("stool:make(), stool:make():named('again')");
    project.limits.shapes.triangles = 10;
    let error = project.model("room.luau").unwrap_err();
    assert_eq!(error.kind, ScriptErrorKind::TooMuchMemory, "{error:?}");
    assert!(error.what.contains("triangles"), "{error:?}");
}

#[test]
fn a_run_places_a_hundred_files_at_most() {
    let names = (0..101).map(|it| format!("ka.file('./stool_{it}.glb')"));
    let names: Vec<String> = names.collect();
    let project = room(&format!("{}, stool:make()", names.join(" and ")));
    for it in 0..101 {
        project.write(&format!("stool_{it}.glb"), STOOL);
    }
    let error = project.model("room.luau").unwrap_err();
    assert!(
        error.what.contains("more than 100 files are placed"),
        "{error:?}"
    );
    assert!(Path::new(&error.file).ends_with("room.luau"), "{error:?}");
}

/// What placing a file of 1 MB costs in a run: no reading is kept from a run to the next, so the window pays it
/// at each change of a setting. Printed, for whoever weighs a cache.
#[test]
fn what_a_placed_file_costs() {
    let demo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/demo/chair.glb");
    let chair = fs::read(demo).unwrap();
    let placed = room("ka.file('./chair.glb'):make()");
    placed.write("chair.glb", &chair);
    let alone = room("");
    let time = |project: &Project| {
        let start = Instant::now();
        made(project);
        start.elapsed()
    };
    // The first runs pay for what is loaded once.
    let (_, _) = (time(&placed), time(&alone));
    let (with, without) = (time(&placed), time(&alone));
    println!(
        "a run that places chair.glb, {} bytes: {with:?}, and {without:?} without it",
        chair.len()
    );
}
