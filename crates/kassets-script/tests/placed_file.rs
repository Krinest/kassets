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
    let project = Project::new(&[("room.kasset", &room)]);
    project.write("stool.glb", STOOL);
    project
}

#[track_caller]
fn made(project: &Project) -> Made {
    let made = project.model("room.kasset");
    made.unwrap_or_else(|error| panic!("{error}"))
}

#[test]
fn a_file_is_an_occurrence() {
    let project = room(
        "stool:make():named('stool_door'),
		stool:make():move(1, 0, 0):named('stool_window')",
    );
    let (made, files) = project.model_with("room.kasset", &Asked::default());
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
    assert_eq!(&*sources[1].script, root.join("room.kasset"));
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
        let error = project.model("room.kasset").unwrap_err();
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
    let error = project.model("room.kasset").unwrap_err();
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
    let error = project.model("room.kasset").unwrap_err();
    assert_eq!(error.kind, ScriptErrorKind::Unreadable, "{error:?}");
    let root = project.around.path().to_string_lossy().into_owned();
    assert!(!error.what.contains(&root), "{error:?}");

    let project = room("ka.file('./room.kasset'):make()");
    let error = project.model("room.kasset").unwrap_err();
    let what = "ka.file reads a .glb, .gltf or .fbx file: a script is asked for with require";
    assert_error(&error, ScriptErrorKind::Failed, Some(3), what);
}

#[test]
fn a_file_counts_in_the_triangles_of_the_run() {
    let mut project = room("stool:make(), stool:make():named('again')");
    project.limits.shapes.triangles = 10;
    let error = project.model("room.kasset").unwrap_err();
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
    let error = project.model("room.kasset").unwrap_err();
    assert!(
        error.what.contains("more than 100 files are placed"),
        "{error:?}"
    );
    assert!(Path::new(&error.file).ends_with("room.kasset"), "{error:?}");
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

/// One triangle, as a buffer of a glTF holds it.
const TRIANGLE: &str =
    "data:application/octet-stream;base64,AAAAAAAAAAAAAAAAAACAPwAAAAAAAAAAAAAAAAAAgD8AAAAA";

/// A glTF whose meshes are one triangle each, of the material at that index. `nodes` and `materials` are
/// written as they are, and `more` goes beside them.
fn gltf(nodes: &str, scene: &str, meshes: &[usize], materials: &str, more: &str) -> String {
    let meshes = meshes.iter().map(|material| {
        format!("{{ \"primitives\": [{{ \"attributes\": {{ \"POSITION\": 0 }}, \"material\": {material} }}] }}")
    });
    let meshes: Vec<String> = meshes.collect();
    format!(
        "{{
\"asset\": {{ \"version\": \"2.0\" }},
\"extensionsUsed\": [\"KHR_node_visibility\"],
\"scene\": 0,
\"scenes\": [{{ \"nodes\": [{scene}] }}],
\"nodes\": [{nodes}],
\"meshes\": [{}],
\"materials\": [{materials}],
\"accessors\": [{{ \"bufferView\": 0, \"componentType\": 5126, \"count\": 3, \"type\": \"VEC3\", \"min\": [0, 0, 0], \"max\": [1, 1, 0] }}],
\"bufferViews\": [{{ \"buffer\": 0, \"byteLength\": 36 }}]{more}
}}",
        meshes.join(", ")
    )
}

/// The buffer, held by the file.
fn inside() -> String {
    format!(", \"buffers\": [{{ \"uri\": \"{TRIANGLE}\", \"byteLength\": 36 }}]")
}

/// A room that places `bench.gltf` once, with what is written.
fn room_of_gltf(bench: &str, make: &str) -> Project {
    let room = format!(
        "local bench = ka.file('./bench.gltf')
return ka.model({{ version = 1, make = function()
\treturn ka.part('room', {{ bench:make({make}) }})
end }})"
    );
    let project = Project::new(&[("room.kasset", &room)]);
    project.write("bench.gltf", bench.as_bytes());
    project
}

/// The tint that the variants give to the piece of a part.
fn tints_of(model: &kassets_core::Model, path: &str) -> Vec<Option<Tint>> {
    let part = model.part_at(path).unwrap_or_else(|| panic!("{path}"));
    let places = Places::of(model);
    let looks = places.looks(&Changes::default());
    let pieces = places.pieces().filter(|it| it.part == part);
    pieces.map(|piece| looks.of(piece).tint).collect()
}

#[test]
fn a_long_name_in_a_file_counts_in_the_memory() {
    let long = "a".repeat(1 << 20);
    let nodes = format!("{{ \"name\": \"{long}\", \"mesh\": 0 }}");
    let bench = gltf(&nodes, "0", &[0], "{ \"name\": \"wood\" }", &inside());
    let room = "local bench = ka.file('./bench.gltf')
return ka.model({ version = 1, make = function()
\tlocal all = {}
\tfor i = 1, 100 do
\t\ttable.insert(all, ka.part('row_' .. i, { bench:make() }))
\tend
\treturn ka.part('room', all)
end })";
    let mut project = Project::new(&[("room.kasset", room)]);
    project.write("bench.gltf", bench.as_bytes());
    project.limits.shapes.bytes = 64 << 20;
    let error = project.model("room.kasset").unwrap_err();
    assert_eq!(error.kind, ScriptErrorKind::TooMuchMemory, "{error:?}");
}

/// A seat and legs of two materials that have the same name.
fn bench_of_two_woods() -> String {
    let nodes = "{ \"name\": \"bench\", \"children\": [1, 2] }, { \"name\": \"seat\", \"mesh\": 0 }, \
                 { \"name\": \"legs\", \"mesh\": 1 }";
    let materials = "{ \"name\": \"wood\" }, { \"name\": \"wood\" }";
    gltf(nodes, "0", &[0, 1], materials, &inside())
}

#[test]
fn a_variant_of_a_file_changes_its_materials() {
    let project = room_of_gltf(&bench_of_two_woods(), "{}, { variant = 'woods-1a2b' }");
    let variant = "version = 1\nname = \"Woods\"\nmodel = \"bench.gltf\"\n\n\
                   [[change]]\non = { material = \"wood\" }\ntint = \"#00aa00\"\n\n\
                   [[change]]\non = { material = \"wood#2\" }\ntint = \"#aa0000\"\n";
    project.write("kassets/variants/woods-1a2b.toml", variant.as_bytes());
    let made = made(&project);
    let model = &made.reading.model;
    assert_eq!(
        tints_of(model, "room/bench/seat"),
        [Some(Tint([0, 170, 0]))]
    );
    assert_eq!(
        tints_of(model, "room/bench/legs"),
        [Some(Tint([170, 0, 0]))]
    );
}

#[test]
fn materials_of_a_file_keep_the_order_of_the_file() {
    // The legs come first, and wear the second wood.
    let nodes = "{ \"name\": \"bench\", \"children\": [1, 2] }, { \"name\": \"legs\", \"mesh\": 1 }, \
                 { \"name\": \"seat\", \"mesh\": 0 }";
    let materials = "{ \"name\": \"wood\" }, { \"name\": \"wood\" }";
    let bench = gltf(nodes, "0", &[0, 1], materials, &inside());
    let project = room_of_gltf(&bench, "");
    let model = made(&project).reading.model;
    let worn = |path: &str| {
        let mesh = model.parts[model.part_at(path).unwrap()].mesh.unwrap();
        let material = model.meshes[mesh].surfaces[0].material.unwrap();
        model.material_key(material)
    };
    assert_eq!(worn("room/bench/seat"), "wood (bench)");
    assert_eq!(worn("room/bench/legs"), "wood (bench)#2");
}

#[test]
fn a_variant_of_a_file_of_several_roots_finds_its_paths() {
    let nodes = "{ \"name\": \"seat\", \"mesh\": 0 }, { \"name\": \"legs\", \"mesh\": 0 }";
    let bench = gltf(nodes, "0, 1", &[0], "{ \"name\": \"wood\" }", &inside());
    let project = room_of_gltf(&bench, "{}, { variant = 'red-1a2b' }");
    let variant = "version = 1\nname = \"Red\"\nmodel = \"bench.gltf\"\n\n\
                   [[change]]\non = { object = \"legs\" }\ntint = \"#aa0000\"\n";
    project.write("kassets/variants/red-1a2b.toml", variant.as_bytes());
    let model = made(&project).reading.model;
    assert_eq!(
        tints_of(&model, "room/bench/legs"),
        [Some(Tint([170, 0, 0]))]
    );
    assert_eq!(tints_of(&model, "room/bench/seat"), [None]);
}

/// A set of two chairs, the first one hidden.
fn set_with_a_hidden_chair() -> String {
    let hidden = "\"extensions\": { \"KHR_node_visibility\": { \"visible\": false } }";
    let nodes = format!(
        "{{ \"name\": \"set\", \"children\": [1, 2, 3] }}, {{ \"name\": \"chair\", \"mesh\": 0, {hidden} }}, \
         {{ \"name\": \"chair\", \"mesh\": 0 }}, {{ \"name\": \"stool\", \"mesh\": 0, {hidden} }}"
    );
    gltf(&nodes, "0", &[0], "{ \"name\": \"wood\" }", &inside())
}

#[test]
fn a_hidden_node_of_a_file_keeps_its_ranks() {
    let project = room_of_gltf(&set_with_a_hidden_chair(), "");
    let model = made(&project).reading.model;
    assert!(model.part_at("room/set/chair#2").is_some());
    assert!(model.part_at("room/set/chair").is_none());
}

#[test]
fn the_findings_of_a_file_keep_their_count() {
    let project = room_of_gltf(&set_with_a_hidden_chair(), "");
    let made = made(&project);
    let findings = made.reading.findings.iter();
    let mut hidden = findings.filter(|it| it.what.contains("not visible"));
    let hidden = hidden.next().expect("the nodes that are hidden");
    assert_eq!(hidden.count, 2, "{hidden:?}");
    assert!(hidden.place.starts_with("bench.gltf: "), "{hidden:?}");
}

#[test]
fn a_mesh_that_nodes_of_a_file_share_is_made_once() {
    let nodes = "{ \"name\": \"pair\", \"children\": [1, 2] }, { \"name\": \"a\", \"mesh\": 0 }, \
                 { \"name\": \"b\", \"mesh\": 0 }";
    let bench = gltf(nodes, "0", &[0], "{ \"name\": \"wood\" }", &inside());
    let mut project = room_of_gltf(&bench, "");
    // The triangle of the file, once.
    project.limits.shapes.triangles = 1;
    let model = made(&project).reading.model;
    let [a, b] =
        ["room/pair/a", "room/pair/b"].map(|it| model.parts[model.part_at(it).unwrap()].mesh);
    assert!(a.is_some() && a == b);
    assert_eq!(model.meshes.len(), 1);
}

#[test]
fn what_a_placed_file_is_made_of_is_followed() {
    let picture = ", \"images\": [{ \"uri\": \"pictures/wood.png\" }], \"textures\": [{ \"source\": 0 }], \
                   \"buffers\": [{ \"uri\": \"bench.bin\", \"byteLength\": 36 }]";
    let material = "{ \"name\": \"wood\", \"pbrMetallicRoughness\": { \"baseColorTexture\": { \"index\": 0 } } }";
    let bench = gltf(
        "{ \"name\": \"bench\", \"mesh\": 0 }",
        "0",
        &[0],
        material,
        picture,
    );
    let project = room_of_gltf(&bench, "");
    let root = project.folder().root().to_owned();
    // Its geometry is not there yet.
    let (made, files) = project.model_with("room.kasset", &Asked::default());
    assert!(made.is_err());
    assert!(files.missing.contains(&root.join("bench.bin")), "{files:?}");

    let triangle = [0_u8; 12]
        .into_iter()
        .chain(1.0_f32.to_le_bytes())
        .chain([0; 8]);
    let triangle = triangle
        .chain([0; 4])
        .chain(1.0_f32.to_le_bytes())
        .chain([0; 4]);
    project.write("bench.bin", &triangle.collect::<Vec<u8>>());
    let (made, files) = project.model_with("room.kasset", &Asked::default());
    made.unwrap_or_else(|error| panic!("{error}"));
    assert!(
        files.read().any(|it| *it == root.join("bench.bin")),
        "{files:?}"
    );
    // The picture may come.
    assert!(
        files.missing.contains(&root.join("pictures/wood.png")),
        "{files:?}"
    );
}

#[test]
fn a_refusal_of_an_export_follows_its_record() {
    let project = room("stool:make()");
    let number = "0".repeat(64);
    let record = format!(
        "version = 1\nfile = \"stool.glb\"\nscript = \"room.kasset\"\ndetail = \"fine\"\n\
         made = \"{number}\"\ncontent = \"{number}\"\nsources = [\"room.kasset\"]\n"
    );
    project.write("kassets/exports/stool.toml", record.as_bytes());
    let (made, files) = project.model_with("room.kasset", &Asked::default());
    let error = made.unwrap_err();
    assert!(error.what.contains("is an export of"), "{error:?}");
    let root = project.folder().root().to_owned();
    let record = root.join("kassets/exports/stool.toml");
    assert!(files.read().any(|it| *it == record), "{files:?}");
}
