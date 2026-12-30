//! `ka render`, through the real binary, with the driver that draws with the processor.

mod common;
// The comparison of the renderer's tests, and the pictures they keep.
#[path = "../../kassets-render/tests/images/compare.rs"]
mod compare;

use std::fs;
use std::path::Path;
use std::process::Output;

use serde_json::{Value, json};
use tempfile::TempDir;

use common::{command, demo, document, gltf, run, text};
use compare::Difference;
use kassets_core::changes::{
    Changes, Layer, LayerId, Layers, Mask, Said, Settings, Share, Target, TextureFile, Tint, Worn,
};
use kassets_core::trials::Trials;
use kassets_core::variants::Variants;
use kassets_core::{Folder, Role, state};
use kassets_render::Picture;

/// The faces of the cube, in the order +X, -X, +Y, -Y, +Z, -Z: a colour says which side is seen.
const RED: [f32; 3] = [0.8, 0.0, 0.0];
const CYAN: [f32; 3] = [0.0, 0.8, 0.8];
const GREEN: [f32; 3] = [0.0, 0.8, 0.0];
const MAGENTA: [f32; 3] = [0.8, 0.0, 0.8];
const BLUE: [f32; 3] = [0.0, 0.0, 0.8];
const YELLOW: [f32; 3] = [0.8, 0.8, 0.0];

/// A folder with `cube.gltf`: a cube of 1 m on the ground, one colour a face.
fn cube() -> TempDir {
    let faces: [([f32; 3], [f32; 3], [f32; 3]); 6] = [
        // The colour, then the right and the top of the face seen from outside.
        (RED, [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]),
        (CYAN, [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]),
        (GREEN, [1.0, 0.0, 0.0], [0.0, 0.0, -1.0]),
        (MAGENTA, [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
        (BLUE, [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        (YELLOW, [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
    ];
    let mut bytes = Vec::new();
    let (mut views, mut accessors) = (Vec::new(), Vec::new());
    let (mut primitives, mut materials) = (Vec::new(), Vec::new());
    for (at, (color, u, v)) in faces.into_iter().enumerate() {
        let normal = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
        let positions = corners.map(|(x, y): (f32, f32)| {
            let middle = [0.0, 0.5, 0.0];
            std::array::from_fn::<f32, 3, _>(|i| {
                middle[i] + (normal[i] + x * u[i] + y * v[i]) / 2.0
            })
        });
        let mut add = |data: Vec<u8>, kind: u32, shape: &str, count: usize| {
            views.push(json!({"buffer": 0, "byteOffset": bytes.len(), "byteLength": data.len()}));
            accessors.push(json!({
                "bufferView": views.len() - 1, "componentType": kind, "count": count, "type": shape,
            }));
            bytes.extend(data);
            accessors.len() - 1
        };
        let floats = |all: [[f32; 3]; 4]| {
            let all = all.into_iter().flatten();
            all.flat_map(f32::to_le_bytes).collect::<Vec<_>>()
        };
        let position = add(floats(positions), 5126, "VEC3", 4);
        let normals = add(floats([normal; 4]), 5126, "VEC3", 4);
        let indices = [0_u16, 1, 2, 0, 2, 3];
        let indices = add(
            indices.into_iter().flat_map(u16::to_le_bytes).collect(),
            5123,
            "SCALAR",
            6,
        );
        primitives.push(json!({
            "attributes": {"POSITION": position, "NORMAL": normals},
            "indices": indices,
            "material": at,
        }));
        let [r, g, b] = color;
        materials.push(json!({
            "pbrMetallicRoughness": {
                "baseColorFactor": [r, g, b, 1.0], "metallicFactor": 0.0, "roughnessFactor": 1.0,
            },
        }));
    }
    let folder = TempDir::new().unwrap();
    let model = gltf(
        json!([{"name": "cube", "mesh": 0}]),
        json!({
            "meshes": [{"primitives": primitives}],
            "materials": materials,
            "accessors": accessors,
            "bufferViews": views,
            "buffers": [{"byteLength": bytes.len(), "uri": "cube.bin"}],
        }),
    );
    fs::write(folder.path().join("cube.bin"), bytes).unwrap();
    fs::write(folder.path().join("cube.gltf"), model).unwrap();
    folder
}

fn done(output: &Output) {
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
}

/// `ka render cube.gltf` and the rest, drawn small by the processor.
fn render(folder: &Path, more: &[&str]) -> Output {
    let mut args = vec!["render", "cube.gltf", "--driver", "software"];
    if !more.contains(&"--size") {
        args.extend(["--size", "128x128"]);
    }
    args.extend(more);
    run(folder, &args)
}

fn picture(path: &Path) -> Picture {
    compare::read(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// The faces of the cube that are seen.
fn faces(picture: &Picture) -> Vec<&'static str> {
    let mut counts = [0_usize; 8];
    for &[r, g, b, _] in picture.rgba.as_chunks::<4>().0 {
        let (most, least) = (r.max(g).max(b), r.min(g).min(b));
        // A pale pixel is the ground, or an edge of the cube mixed with what is behind it.
        if u16::from(least) * 2 >= u16::from(most) || most < 30 {
            continue;
        }
        let high = |value: u8| usize::from(u16::from(value) * 5 > u16::from(most) * 3);
        counts[high(r) * 4 + high(g) * 2 + high(b)] += 1;
    }
    let names = ["", "blue", "green", "cyan", "red", "magenta", "yellow", ""];
    let enough = picture.rgba.len() / 4 / 100;
    let seen = counts.into_iter().zip(names);
    seen.filter(|&(count, _)| count > enough)
        .map(|(_, name)| name)
        .collect()
}

#[test]
fn a_picture_is_made_without_a_display() {
    // `run` gives the command an empty environment: no display is named in it.
    let here = TempDir::new().unwrap();
    let chair = demo().join("chair.fbx");
    let output = run(here.path(), &["render", chair.to_str().unwrap()]);
    done(&output);
    assert_eq!(text(&output.stdout), "chair.png: 1024 x 1024\n");
    let made = picture(&here.path().join("chair.png"));
    assert_eq!((made.width, made.height), (1024, 1024));
    // CI has no card: it is said.
    let said = text(&output.stderr);
    assert!(said.contains("no graphics card"), "{said}");
    let files: Vec<_> = fs::read_dir(here.path()).unwrap().collect();
    assert_eq!(files.len(), 1, "nothing else is left: {files:?}");

    // The same picture as the renderer's own, from the same model: one request, one picture.
    let chair = demo().join("chair.glb");
    let chair = chair.to_str().unwrap();
    let args = ["render", chair, "--size", "384x384", "--output", "kept.png"];
    done(&run(here.path(), &args));
    compare::assert_looks_like_the_kept("chair", &picture(&here.path().join("kept.png")));
}

#[test]
fn each_named_view_shows_its_side() {
    let folder = cube();
    let seen = |view: &str, more: &[&str]| {
        let mut args = vec!["--view", view, "--output", "view.png", "--force"];
        args.extend(more);
        done(&render(folder.path(), &args));
        faces(&picture(&folder.path().join("view.png")))
    };
    assert_eq!(seen("front", &[]), ["blue"]);
    assert_eq!(seen("right", &[]), ["red"]);
    assert_eq!(seen("back", &[]), ["yellow"]);
    assert_eq!(seen("left", &[]), ["cyan"]);
    assert_eq!(seen("top", &[]), ["green"]);
    assert_eq!(seen("three-quarters", &[]), ["blue", "green", "red"]);
    assert_eq!(seen("eye-level", &[]), ["blue", "green", "red"]);
    // Eyes lower than the top of the cube.
    assert_eq!(seen("eye-level", &["--eye-height", "0.5"]), ["blue", "red"]);
}

#[test]
fn the_json_gives_the_camera_used() {
    let folder = cube();
    let args = ["--view", "eye-level", "--distance", "4", "--fov", "45"];
    let args = [&args[..], &["--output", "first.png", "--json"]].concat();
    let output = render(folder.path(), &args);
    done(&output);
    let found = document(&output);
    assert_eq!(found["version"], 1);
    assert_eq!(found["error"], Value::Null);
    assert_eq!(found["file"], "first.png");
    assert_eq!(
        (&found["width"], &found["height"]),
        (&json!(128), &json!(128))
    );
    assert_eq!(found["adapter"]["driver"], "software");
    assert!(found["adapter"]["name"].is_string());
    assert_eq!(found["findings"], json!([]));
    assert_eq!(found["drawing_findings"], json!([]));
    let camera = &found["camera"];
    assert_eq!(camera["target"], json!([0.0, 0.5, 0.0]));
    assert_eq!(camera["field_of_view"], 45.0);
    assert_eq!(camera["yaw"], 35.0);
    let distance = camera["distance"].as_f64().unwrap();
    assert!((distance - 4.0_f64.hypot(1.1)).abs() < 1e-5, "{distance}");

    let first = fs::read(folder.path().join("first.png")).unwrap();
    fs::write(folder.path().join("camera.json"), camera.to_string()).unwrap();
    for (name, given) in [
        ("text.png", camera.to_string()),
        ("file.png", "camera.json".into()),
    ] {
        done(&render(
            folder.path(),
            &["--camera", &given, "--output", name],
        ));
        assert_eq!(fs::read(folder.path().join(name)).unwrap(), first, "{name}");
    }
}

#[test]
fn the_command_line_renders_from_a_view() {
    let project = TempDir::new().unwrap();
    let folder = project.path().join("cubes");
    fs::create_dir(&folder).unwrap();
    let made = cube();
    for entry in fs::read_dir(made.path()).unwrap() {
        let path = entry.unwrap().path();
        fs::copy(&path, folder.join(path.file_name().unwrap())).unwrap();
    }
    let numbers = [
        "--eye-height",
        "0.45",
        "--distance",
        "2.2",
        "--fov",
        "47.5",
        "--direction",
        "-72.3",
    ];
    // At the root of the project, above the folder of the model.
    let keep = [&["views", "keep", "Across the table"][..], &numbers].concat();
    done(&run(project.path(), &keep));
    let kept = fs::read_dir(project.path().join("kassets/views")).unwrap();
    let file = kept.last().unwrap().unwrap().file_name();
    let file = file.to_str().unwrap();

    let drawn = |name: &str, args: &[&str]| {
        let args = [args, &["--output", name, "--json"]].concat();
        let output = render(&folder, &args);
        done(&output);
        let bytes = fs::read(folder.join(name)).unwrap();
        (bytes, document(&output))
    };
    let (expected, said) = drawn(
        "numbers.png",
        &[&["--view", "eye-level"][..], &numbers].concat(),
    );
    assert_eq!(said["view"], Value::Null);
    let camera = &said["camera"];
    assert_eq!(
        faces(&picture(&folder.join("numbers.png"))),
        ["blue", "cyan"]
    );
    let stem = file.strip_suffix(".toml").unwrap();
    for (at, given) in ["Across the table", file, stem].into_iter().enumerate() {
        let (bytes, said) = drawn(&format!("{at}.png"), &["--view", given]);
        assert!(bytes == expected, "{given}");
        assert_eq!(&said["camera"], camera);
        assert_eq!(
            said["view"],
            json!({"name": "Across the table", "file": file})
        );
    }

    // Those that are always there win over a file written by hand.
    let front = project.path().join("kassets/views/front.toml");
    let by_hand = "name = \"Front\"\nheight = 1\ndistance = 9\nfov = 20\ndirection = 180\n";
    fs::write(&front, by_hand).unwrap();
    for given in ["front", "Front"] {
        let (_, said) = drawn(&format!("{given}.png"), &["--view", given]);
        assert_eq!(
            (&said["view"], &said["camera"]["yaw"]),
            (&Value::Null, &json!(0.0))
        );
    }
    assert_eq!(
        drawn("file.png", &["--view", "front.toml"]).1["camera"]["yaw"],
        180.0
    );

    let refused = |args: &[&str], code: i32| {
        let output = render(&folder, &[args, &["--output", "refused.png"]].concat());
        let why = text(&output.stderr);
        assert_eq!(output.status.code(), Some(code), "{args:?}: {why}");
        assert!(!folder.join("refused.png").exists(), "{args:?}");
        why
    };
    let why = refused(&["--view", "Table"], 2);
    assert!(
        why.contains("three-quarters") && why.contains("Across the table"),
        "{why}"
    );
    refused(&["--view", "Across the table", "--fov", "50"], 2);
    refused(&["--view", "Across the table", "--camera", "{}"], 2);
    fs::copy(
        front.with_file_name(file),
        front.with_file_name("twin.toml"),
    )
    .unwrap();
    let why = refused(&["--view", "Across the table"], 2);
    assert!(why.contains(file) && why.contains("twin.toml"), "{why}");
    fs::write(&front, by_hand.replace("20", "0")).unwrap();
    let why = refused(&["--view", "front.toml"], 3);
    assert!(why.contains("line 4"), "{why}");
}

#[test]
fn an_existing_file_is_not_replaced() {
    let folder = cube();
    let path = folder.path().join("cube.png");
    fs::write(&path, "kept").unwrap();
    let output = render(folder.path(), &[]);
    assert_eq!(output.status.code(), Some(2));
    let said = text(&output.stderr);
    assert!(
        said.contains("cube.png") && said.contains("--force"),
        "{said}"
    );
    assert_eq!(fs::read(&path).unwrap(), b"kept");
    done(&render(folder.path(), &["--force"]));
    assert_eq!(picture(&path).width, 128);
}

#[test]
fn a_picture_of_the_model_is_never_written_over() {
    let folder = TempDir::new().unwrap();
    let path = folder.path().join("skin.png");
    let chair = demo().join("textures/fabric_basecolor.png");
    fs::copy(chair, &path).unwrap();
    let model = gltf(
        json!([{"name": "thing", "mesh": 0}]),
        json!({
            "images": [{"uri": "skin.png"}],
            "textures": [{"source": 0}],
            "materials": [{"pbrMetallicRoughness": {"baseColorTexture": {"index": 0}}}],
            "meshes": [{"primitives": [{"attributes": {"POSITION": 0}, "material": 0}]}],
        }),
    );
    fs::write(folder.path().join("model.gltf"), model).unwrap();
    let before = fs::read(&path).unwrap();
    let args = ["render", "model.gltf", "--output", "skin.png", "--force"];
    let output = run(folder.path(), &args);
    assert_eq!(output.status.code(), Some(2), "{}", text(&output.stderr));
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn no_graphics_card_says_so() {
    let folder = cube();
    // CI has no card: asking for one finds none.
    let output = run(
        folder.path(),
        &["render", "cube.gltf", "--driver", "card", "--json"],
    );
    assert_eq!(output.status.code(), Some(4), "{}", text(&output.stderr));
    let found = document(&output);
    assert_eq!(found["error"]["kind"], "no_graphics");
    let message = found["error"]["message"].as_str().unwrap();
    assert!(message.starts_with("no graphics card"), "{message}");

    // And without any driver at all.
    let home = TempDir::new().unwrap();
    let binary = Path::new(env!("CARGO_BIN_EXE_kassets"));
    let output = command(binary, folder.path(), &home)
        .args(["render", "cube.gltf"])
        .env("VK_DRIVER_FILES", "/nonexistent")
        .env("VK_ICD_FILENAMES", "/nonexistent")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(4));
    let said = text(&output.stderr);
    assert!(
        said.contains("no graphics card") && said.contains("processor"),
        "{said}"
    );
    assert!(!folder.path().join("cube.png").exists());
}

#[test]
fn the_other_commands_open_no_device() {
    // The loader of Vulkan then says everything it does.
    let loud = |args: &[&str]| {
        let home = TempDir::new().unwrap();
        let binary = Path::new(env!("CARGO_BIN_EXE_kassets"));
        let folder = cube();
        let output = command(binary, folder.path(), &home)
            .args(args)
            .env("VK_LOADER_DEBUG", "all")
            .output()
            .unwrap();
        done(&output);
        output.stderr.len()
    };
    assert_eq!(loud(&["--version"]), 0);
    assert_eq!(loud(&["inspect", "cube.gltf"]), 0);
    assert!(loud(&["render", "cube.gltf", "--size", "16x16"]) > 1000);
}

#[test]
fn the_standard_output_takes_the_picture() {
    let folder = cube();
    let output = render(folder.path(), &["--output", "-"]);
    done(&output);
    assert!(output.stdout.starts_with(b"\x89PNG\r\n"));
    fs::write(folder.path().join("piped.png"), &output.stdout).unwrap();
    assert_eq!(picture(&folder.path().join("piped.png")).width, 128);
    assert!(!folder.path().join("cube.png").exists());
}

#[test]
fn the_options_change_the_picture() {
    let folder = cube();
    let made = |more: &[&str]| {
        let args = [&["--output", "a.png", "--force"], more].concat();
        done(&render(folder.path(), &args));
        picture(&folder.path().join("a.png"))
    };
    let usual = made(&[]);
    for more in [
        &["--grid"][..],
        &["--light", "-120,20"],
        &["--background", "transparent"],
    ] {
        assert!(
            !Difference::between(&usual, &made(more))
                .unwrap()
                .is_tolerated(),
            "{more:?}"
        );
    }
    assert_eq!(made(&["--background", "transparent"]).rgba[..4], [0; 4]);
    let wide = made(&["--size", "200x100", "--textures", "sharp"]);
    assert_eq!((wide.width, wide.height), (200, 100));
}

/// A folder with `plate.gltf`: a plate of 1 m that stands, with a texture of four pixels.
fn plate() -> TempDir {
    let folder = TempDir::new().unwrap();
    let positions = [
        0.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0, 0.0,
    ];
    let normals = [0.0_f32, 0.0, 1.0].repeat(4);
    let places = [0.0_f32, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0];
    let floats = positions.iter().chain(&normals).chain(&places);
    let mut bytes: Vec<u8> = floats.flat_map(|it| it.to_le_bytes()).collect();
    bytes.extend(
        [0_u16, 1, 2, 0, 2, 3]
            .iter()
            .flat_map(|at| at.to_le_bytes()),
    );
    let model = gltf(
        json!([{"name": "plate", "mesh": 0}]),
        json!({
            "meshes": [{"primitives": [{
                "attributes": {"POSITION": 0, "NORMAL": 1, "TEXCOORD_0": 2},
                "indices": 3, "material": 0,
            }]}],
            "materials": [{"pbrMetallicRoughness": {
                "baseColorTexture": {"index": 0}, "metallicFactor": 0.0,
            }}],
            "textures": [{"source": 0}],
            "images": [{"uri": "tiles.png"}],
            "accessors": [
                {"bufferView": 0, "componentType": 5126, "count": 4, "type": "VEC3"},
                {"bufferView": 1, "componentType": 5126, "count": 4, "type": "VEC3"},
                {"bufferView": 2, "componentType": 5126, "count": 4, "type": "VEC2"},
                {"bufferView": 3, "componentType": 5123, "count": 6, "type": "SCALAR"},
            ],
            "bufferViews": [
                {"buffer": 0, "byteOffset": 0, "byteLength": 48},
                {"buffer": 0, "byteOffset": 48, "byteLength": 48},
                {"buffer": 0, "byteOffset": 96, "byteLength": 32},
                {"buffer": 0, "byteOffset": 128, "byteLength": 12},
            ],
            "buffers": [{"byteLength": bytes.len(), "uri": "plate.bin"}],
        }),
    );
    let tiles = Picture {
        width: 2,
        height: 2,
        rgba: [
            [200, 30, 30, 255],
            [30, 200, 30, 255],
            [30, 30, 200, 255],
            [200; 4],
        ]
        .concat(),
    };
    fs::write(folder.path().join("tiles.png"), tiles.png().unwrap()).unwrap();
    fs::write(folder.path().join("plate.bin"), bytes).unwrap();
    fs::write(folder.path().join("plate.gltf"), model).unwrap();
    folder
}

/// Draws the plate from the front: the picture, and what is said of it.
fn plated(folder: &Path, more: &[&str]) -> (Picture, Output) {
    let args = [
        "render",
        "plate.gltf",
        "--driver",
        "software",
        "--view",
        "front",
    ];
    let made = ["--size", "128x128", "--output", "a.png", "--force"];
    let output = run(folder, &[&args[..], &made, more].concat());
    done(&output);
    (picture(&folder.join("a.png")), output)
}

fn says(folder: &Path, text: &str) {
    fs::write(folder.join("kassets.toml"), text).unwrap();
}

#[test]
fn the_option_goes_over_the_project() {
    let folder = plate();
    let folder = folder.path();
    let made = |more: &[&str]| plated(folder, more).0;
    let (smooth, sharp) = (made(&[]), made(&["--textures", "sharp"]));
    let is_same = |one: &Picture, other: &Picture| one.rgba == other.rgba;
    let difference = Difference::between(&smooth, &sharp).unwrap();
    assert!(!difference.is_tolerated(), "{difference}");

    says(folder, "[render]\ntextures = \"sharp\"\n");
    assert!(is_same(&made(&[]), &sharp));
    assert!(is_same(&made(&["--textures", "smooth"]), &smooth));
    says(folder, "[render]\ntextures = \"smooth\"\n");
    assert!(is_same(&made(&[]), &smooth));
    assert!(is_same(&made(&["--textures", "sharp"]), &sharp));
}

#[test]
fn a_render_says_which_filter_it_used() {
    let folder = plate();
    let folder = folder.path();
    let said = |more: &[&str]| {
        let found = document(&plated(folder, &[&["--json"], more].concat()).1);
        found["textures"].clone()
    };
    let line = |more: &[&str]| text(&plated(folder, more).1.stdout);
    assert_eq!(said(&[]), json!({"filter": "smooth", "from": "default"}));
    assert_eq!(line(&[]), "a.png: 128 x 128\n");
    let option = ["--textures", "sharp"];
    assert_eq!(said(&option), json!({"filter": "sharp", "from": "option"}));
    assert_eq!(line(&option), "a.png: 128 x 128, sharp textures\n");

    says(folder, "[render]\ntextures = \"sharp\"\n");
    assert_eq!(said(&[]), json!({"filter": "sharp", "from": "project"}));
    let expected = "a.png: 128 x 128, sharp textures, as the project says\n";
    assert_eq!(line(&[]), expected);
    let option = ["--textures", "smooth"];
    assert_eq!(said(&option), json!({"filter": "smooth", "from": "option"}));

    // What is not understood is said, and the picture is made.
    says(folder, "[render]\ntextures = \"crisp\"\n");
    let (_, output) = plated(folder, &["--json"]);
    let found = document(&output);
    let default = json!({"filter": "smooth", "from": "default"});
    assert_eq!(found["textures"], default);
    let finding = &found["drawing_findings"][0];
    assert_eq!(finding["kind"], "not_read");
    assert!(finding["message"].as_str().unwrap().contains("line 2"));
    assert!(text(&output.stderr).contains("kassets.toml"));
    let (_, output) = plated(folder, &["--textures", "sharp"]);
    // The option goes over it: there is nothing to say. The driver may have its own words there.
    assert!(!text(&output.stderr).contains("kassets.toml"));
}

#[test]
fn a_model_is_drawn_with_its_trial() {
    let (folder, home) = (cube(), TempDir::new().unwrap());
    let run = |more: &[&str]| {
        let mut args = vec!["render", "cube.gltf", "--driver", "software"];
        args.extend(["--size", "128x128", "--force"]);
        args.extend(more);
        let binary = Path::new(env!("CARGO_BIN_EXE_kassets"));
        let output = command(binary, folder.path(), &home).args(args).output();
        output.expect("kassets starts")
    };
    let render = |more: &[&str]| {
        let output = run(&[&["--output", "a.png"][..], more].concat());
        done(&output);
        (picture(&folder.path().join("a.png")), text(&output.stderr))
    };
    let (opened, _) = render(&[]);
    let (same, said) = render(&["--trial"]);
    assert!(same == opened);
    assert!(said.contains("nothing is changed"), "{said}");

    let state = state::path(Some(home.path().as_os_str()), None).unwrap();
    let real = fs::canonicalize(folder.path()).unwrap();
    let real_folder = Folder::open(&real).unwrap();
    let trial = Trials::beside(&state).open(&real_folder, &real.join("cube.gltf"));
    let file = trial.unwrap().file;
    let mut changes = Changes::default();
    let blue = Settings {
        tint: Some(Said::To(Tint([0, 0, 220]))),
        ..Settings::default()
    };
    changes.put(Target::Model, blue);
    file.give(changes);
    file.write().unwrap();
    // Only when it is asked for.
    assert!(render(&[]).0 == opened);
    assert_eq!(faces(&render(&["--trial"]).0), ["blue"]);

    // With a texture: the last picture is one, of a cube seen on a grey. Then one that is gone.
    let worn = |name: &str| {
        let color = TextureFile::inside(Path::new(name)).unwrap();
        let texture = Worn::new([(Role::Colour, color)].into()).unwrap();
        let mut changes = Changes::default();
        let settings = Settings {
            texture: Some(Said::To(texture)),
            ..Settings::default()
        };
        changes.put(Target::Model, settings);
        file.give(changes);
        file.write().unwrap();
    };
    fs::copy(folder.path().join("a.png"), folder.path().join("wood.png")).unwrap();
    worn("wood.png");
    let (dressed, said) = render(&["--trial"]);
    assert!(dressed != opened, "{said}");
    let before = fs::read(folder.path().join("wood.png")).unwrap();
    let refused = run(&["--trial", "--output", "wood.png"]);
    assert_eq!(refused.status.code(), Some(2));
    assert!(fs::read(folder.path().join("wood.png")).unwrap() == before);
    worn("gone.png");
    let (same, said) = render(&["--trial"]);
    assert!(same == opened);
    assert!(
        said.contains("gone.png") && said.contains("cannot be worn"),
        "{said}"
    );

    // With layers: one too many, and the picture of one of them is never written over.
    let layered = |count: u64| {
        let color = TextureFile::inside(Path::new("wood.png")).unwrap();
        let layer = |id: u64| Layer {
            id: LayerId::new(id).unwrap(),
            name: "made".into(),
            strength: Share::new(1.0).unwrap(),
            mask: Mask::Everywhere,
            settings: Settings {
                tint: Some(Said::To(Tint([0, 0, 220]))),
                texture: Worn::new([(Role::Colour, color.clone())].into()).map(Said::To),
                ..Settings::default()
            },
        };
        let mut changes = Changes::default();
        let layers = Layers {
            list: (1..=count).map(layer).collect(),
            ..Layers::default()
        };
        changes.put_layers(Target::Model, layers);
        file.give(changes);
        file.write().unwrap();
    };
    layered(1);
    let (picture, said) = render(&["--trial"]);
    assert_eq!(faces(&picture), ["blue"]);
    assert!(!said.contains("layers"), "{said}");
    let refused = run(&["--trial", "--output", "wood.png"]);
    assert_eq!(refused.status.code(), Some(2));
    assert!(fs::read(folder.path().join("wood.png")).unwrap() == before);
    layered(6);
    assert!(render(&["--trial"]).1.contains("more than 5 layers"));
}

#[test]
fn a_wrong_command_is_refused_before_anything_is_written() {
    let folder = cube();
    let camera = r#"{"target":[0,0,0],"yaw":0,"pitch":0,"distance":-1,"field_of_view":30}"#;
    let wrong: &[&[&str]] = &[
        &["--output", "cube.jpg"],
        &["--output", "cube"],
        &["--output", "-", "--json"],
        &["--size", "0x10"],
        &["--size", "10"],
        &["--size", "8193x10"],
        &["--view", "below"],
        &["--eye-height", "1"],
        &["--view", "eye-level", "--fov", "200"],
        &["--view", "eye-level", "--distance", "0"],
        &["--view", "eye-level", "--direction", "top"],
        &["--view", "front", "--direction", "0"],
        &["--view", "front", "--camera", "{}"],
        &["--camera", "{}"],
        &["--camera", camera],
        &["--light", "0,100"],
        &["--light", "nan,10"],
        &["--background", "white"],
    ];
    for more in wrong {
        let output = render(folder.path(), more);
        assert_eq!(
            output.status.code(),
            Some(2),
            "{more:?}: {}",
            text(&output.stderr)
        );
        assert!(
            output.stdout.is_empty() || more.contains(&"--json"),
            "{more:?}"
        );
    }
    let missing = render(folder.path(), &["--camera", "missing.json"]);
    assert_eq!(missing.status.code(), Some(3));
    assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 2);
}

#[test]
fn a_model_that_shows_nothing_has_no_picture() {
    let folder = TempDir::new().unwrap();
    let model = gltf(json!([{"name": "empty"}]), json!({}));
    fs::write(folder.path().join("model.gltf"), model).unwrap();
    let output = run(folder.path(), &["render", "model.gltf", "--json"]);
    assert_eq!(output.status.code(), Some(1), "{}", text(&output.stderr));
    assert_eq!(document(&output)["error"]["kind"], "nothing_shown");
}

/// Runs `ka render` on the cube in a home that stays, for its trials.
fn render_in(folder: &Path, home: &TempDir, more: &[&str]) -> Output {
    let mut args = vec!["render", "cube.gltf", "--driver", "software"];
    args.extend(["--size", "128x128", "--force", "--output", "a.png"]);
    args.extend(more);
    let binary = Path::new(env!("CARGO_BIN_EXE_kassets"));
    let output = command(binary, folder, home).args(args).output();
    output.expect("kassets starts")
}

/// The faces seen on the cube, and what was said.
fn seen(folder: &Path, home: &TempDir, more: &[&str]) -> (Vec<&'static str>, String) {
    let output = render_in(folder, home, more);
    done(&output);
    let picture = picture(&folder.join("a.png"));
    (faces(&picture), text(&output.stderr))
}

fn tinted(target: Target, color: [u8; 3]) -> Changes {
    let mut changes = Changes::default();
    let settings = Settings {
        tint: Some(Said::To(Tint(color))),
        ..Settings::default()
    };
    changes.put(target, settings);
    changes
}

const BLUE_TINT: [u8; 3] = [0, 0, 220];
const GREEN_TINT: [u8; 3] = [0, 220, 0];

/// The variants of the folder, and the real path of its cube.
fn variants_of(folder: &Path) -> (Variants, std::path::PathBuf) {
    let real = fs::canonicalize(folder).unwrap();
    let variants = Variants::of(&Folder::open(&real).unwrap()).unwrap();
    (variants, real.join("cube.gltf"))
}

#[test]
fn a_variant_is_rendered_by_its_name() {
    let (folder, home) = (cube(), TempDir::new().unwrap());
    let from = folder.path();
    let (variants, model) = variants_of(from);
    let blue = tinted(Target::Model, BLUE_TINT);
    let kept = variants.keep(&model, "\u{c9}t\u{e9}", &blue).unwrap();

    // The name however its accents are stored, with spaces around it, or the file.
    let file = format!("{}.toml", kept.file);
    for given in [" E\u{301}te\u{301} ", "\u{c9}t\u{e9}", &kept.file, &file] {
        let (faces, said) = seen(from, &home, &["--variant", given]);
        assert_eq!(faces, ["blue"], "{given}: {said}");
    }
    let drawn = document(&render_in(from, &home, &["--variant", &file, "--json"]));
    let expected = json!({"name": "\u{c9}t\u{e9}", "file": file});
    assert_eq!(drawn["variant"], expected, "{drawn}");
    let without = document(&render_in(from, &home, &["--json"]));
    assert_eq!(without["variant"], Value::Null);

    // Without a trial of its own, the variant is drawn, and it is said.
    let (faces, said) = seen(from, &home, &["--variant", &file, "--trial"]);
    assert_eq!(faces, ["blue"]);
    assert!(said.contains("nothing is tried on this variant"), "{said}");

    // Its trial, and not the one of the model.
    let state = state::path(Some(home.path().as_os_str()), None).unwrap();
    let trials = Trials::beside(&state);
    let opened_folder = Folder::open(model.parent().unwrap()).unwrap();
    let trial = trials.open_on(&opened_folder, &kept).unwrap().file;
    trial.give(tinted(Target::Model, GREEN_TINT));
    trial.write().unwrap();
    let (faces, said) = seen(from, &home, &["--variant", &file, "--trial"]);
    assert_eq!(faces, ["green"], "{said}");
    assert!(!said.contains("changed by something else"), "{said}");
    assert_eq!(seen(from, &home, &["--variant", &file]).0, ["blue"]);
    assert!(
        seen(from, &home, &["--trial"])
            .1
            .contains("nothing is changed")
    );

    // The variant was changed under its trial.
    let red = tinted(Target::Model, [220, 0, 0]);
    variants.keep_over(&kept, &red).unwrap();
    let (faces, said) = seen(from, &home, &["--variant", &file, "--trial"]);
    assert_eq!(faces, ["green"]);
    assert!(said.contains("changed by something else"), "{said}");

    // A name the model does not have: those it has are said. Those of another model are not taken.
    fs::copy(&model, model.with_file_name("other.gltf")).unwrap();
    let other = model.with_file_name("other.gltf");
    variants.keep(&other, "Elsewhere", &blue).unwrap();
    let refused = render_in(from, &home, &["--variant", "Elsewhere"]);
    assert_eq!(refused.status.code(), Some(2));
    let said = text(&refused.stderr);
    assert!(said.contains("\u{c9}t\u{e9}"), "{said}");
}

#[test]
fn a_variant_that_a_script_places_is_drawn() {
    let folder = TempDir::new().unwrap();
    let write = |name: &str, text: &str| {
        let path = folder.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    };
    write(
        "box.kasset",
        "return ka.model({ version = 1, make = function() return ka.part('box', { ka.box(1, 1, 1) }) end })",
    );
    write(
        "shelf.kasset",
        "local box = require('./box.kasset')
        return ka.model({ version = 1, make = function()
            return ka.part('shelf', { box:make({}, { variant = 'blue' }) })
        end })",
    );
    write(
        "kassets/variants/blue.toml",
        "version = 1\nname = \"Blue\"\nmodel = \"box.kasset\"\n\n[[change]]\non = \"model\"\ntint = \"#0000dc\"\n",
    );
    let args = ["render", "shelf.kasset", "--driver", "software", "--size"];
    let args = [&args[..], &["128x128", "--output", "a.png"]].concat();
    done(&run(folder.path(), &args));
    assert_eq!(faces(&picture(&folder.path().join("a.png"))), ["blue"]);
}

#[test]
fn two_of_the_same_name_are_told_apart() {
    let (folder, home) = (cube(), TempDir::new().unwrap());
    let from = folder.path();
    let (variants, model) = variants_of(from);
    let blue = variants.keep(&model, "Seat", &tinted(Target::Model, BLUE_TINT));
    let green = variants.keep(&model, "Seat", &tinted(Target::Model, GREEN_TINT));
    let (blue, green) = (blue.unwrap().file, green.unwrap().file);

    let refused = render_in(from, &home, &["--variant", "Seat", "--json"]);
    assert_eq!(refused.status.code(), Some(2));
    assert!(!from.join("a.png").exists());
    let error = &document(&refused)["error"];
    assert_eq!(error["kind"], "usage");
    let message = error["message"].as_str().unwrap();
    // Each one as it is to be given.
    for (file, face) in [(blue, "blue"), (green, "green")] {
        let file = format!("{file}.toml");
        assert!(message.contains(&format!("--variant {file}")), "{message}");
        assert_eq!(seen(from, &home, &["--variant", &file]).0, [face]);
    }
}

#[test]
fn a_variant_that_does_not_fit_any_more_is_said() {
    let (folder, home) = (cube(), TempDir::new().unwrap());
    let from = folder.path();
    let (variants, model) = variants_of(from);
    let mut changes = tinted(Target::Model, BLUE_TINT);
    let gone = Target::Object("cube_left".into());
    let green = Settings {
        tint: Some(Said::To(Tint(GREEN_TINT))),
        ..Settings::default()
    };
    changes.put(gone, green);
    variants.keep(&model, "Old", &changes).unwrap();

    // The picture is made all the same.
    let (faces, said) = seen(from, &home, &["--variant", "Old"]);
    assert_eq!(faces, ["blue"]);
    assert!(said.contains("cube_left"), "{said}");
    assert!(said.contains("It may be object `cube`"), "{said}");
    let drawn = document(&render_in(from, &home, &["--variant", "Old", "--json"]));
    let finding = &drawn["drawing_findings"][0];
    assert_eq!(finding["kind"], "part_gone", "{drawn}");
    assert_eq!(finding["place"], "object `cube_left`");
}

/// The folder of the cube with `box.gltf` too: the same one half as large, that its file puts at
/// `BOX_AT`.
fn cube_and_box() -> TempDir {
    let folder = cube();
    let text = fs::read_to_string(folder.path().join("cube.gltf")).unwrap();
    let mut model: Value = serde_json::from_str(&text).unwrap();
    model["nodes"][0]["scale"] = json!([0.5, 0.5, 0.5]);
    model["nodes"][0]["translation"] = json!(BOX_AT);
    fs::write(folder.path().join("box.gltf"), model.to_string()).unwrap();
    folder
}

const BOX_AT: [f64; 3] = [3.0, 1.0, 0.0];

/// These columns of a picture, from the first to before the last.
fn columns(picture: &Picture, from: u32, to: u32) -> Picture {
    let rows = picture.rgba.chunks_exact(4 * picture.width as usize);
    let part = rows.flat_map(|row| &row[4 * from as usize..4 * to as usize]);
    Picture {
        width: to - from,
        height: picture.height,
        rgba: part.copied().collect(),
    }
}

fn looks_the_same(one: &Picture, other: &Picture) -> bool {
    let difference = Difference::between(one, other).expect("two pictures of one size");
    difference.is_tolerated()
}

#[test]
fn a_render_under_a_curtain_is_cut_where_it_is_said() {
    let folder = cube_and_box();
    let drawn = |model: &str, name: &str, more: &[&str]| {
        let mut args = vec!["render", model, "--driver", "software", "--json"];
        args.extend(["--size", "128x128", "--output", name]);
        args.extend(more);
        let output = run(folder.path(), &args);
        done(&output);
        (picture(&folder.path().join(name)), document(&output))
    };
    let (middle, said) = drawn("cube.gltf", "middle.png", &["--curtain", "box.gltf"]);
    // The larger one fills the picture as it does alone, and the other stands where it does.
    let (own, alone) = drawn("cube.gltf", "own.png", &[]);
    assert_eq!(said["camera"], alone["camera"]);
    let mut there = alone["camera"].clone();
    for (axis, moved) in BOX_AT.into_iter().enumerate() {
        let at = there["target"][axis].as_f64().unwrap();
        there["target"][axis] = json!(at + moved);
    }
    let (theirs, _) = drawn("box.gltf", "theirs.png", &["--camera", &there.to_string()]);
    assert!(!looks_the_same(&own, &theirs));

    for (at, line) in [("0", 0), ("0.3", 38), ("0.5", 64), ("1", 128)] {
        let name = format!("at-{at}.png");
        let more = ["--curtain", "box.gltf", "--at", at];
        let (both, said) = drawn("cube.gltf", &name, &more);
        for (alone, from, to) in [(&own, 0, line), (&theirs, line, 128)] {
            let [obtained, expected] = [&both, alone].map(|it| columns(it, from, to));
            assert!(looks_the_same(&obtained, &expected), "{at}: {from} to {to}");
        }
        let other = &said["other"];
        assert_eq!(
            (&other["way"], &other["model"]),
            (&json!("curtain"), &json!("box.gltf"))
        );
        let expected: f64 = at.parse().unwrap();
        assert_eq!(other["at"].as_f64(), Some(expected));
        if at == "0.5" {
            assert!(both == middle, "it is in the middle when nothing is said");
        }
    }
}

/// A red stool whose width is a setting.
const STOOL: &str = "local red = ka.material('red', { tint = '#cc0000', roughness = 1 })
return ka.model({ version = 1,
settings = { ka.length('width', 0.4, { min = 0.2, max = 1.2 }) },
make = function(s)
return ka.part('stool', { ka.box(s.width, 0.4, 0.3):paint(red) })
end })";

/// How many columns have something red, and the lowest row that has.
fn red_part(picture: &Picture) -> (usize, usize) {
    let width = picture.width as usize;
    let pixels = picture.rgba.as_chunks::<4>().0.iter().enumerate();
    let red = pixels.filter(|(_, [r, g, b, _])| *r > 60 && *r / 2 > (*g).max(*b));
    let places: Vec<_> = red.map(|(at, _)| (at % width, at / width)).collect();
    let across = (0..width).filter(|x| places.iter().any(|place| place.0 == *x));
    let lowest = places.iter().map(|place| place.1).max();
    (across.count(), lowest.expect("something red"))
}

/// They are for the window, over its picture. A small picture is drawn the same way.
#[test]
fn a_point_is_in_no_picture_that_is_written() {
    let folder = TempDir::new().unwrap();
    let drawn = |name: &str, point: &str| {
        let script = format!(
            "return ka.model({{ version = 1, make = function()
return ka.part('block', {{ ka.box(1, 1, 1){point} }})
end }})"
        );
        fs::write(folder.path().join("block.kasset"), script).unwrap();
        let mut args = vec!["render", "block.kasset", "--driver", "software"];
        args.extend(["--size", "128x128", "--output", name]);
        done(&run(folder.path(), &args));
        picture(&folder.path().join(name))
    };
    let without = drawn("without.png", "");
    let with = drawn("with.png", ", ka.point('top'):move(0.2, 0.3, 0.6)");
    assert_eq!(without.rgba, with.rgba);
}

/// Without one picture, the image of a sign is drawn over the faces it lies on.
#[test]
fn a_sign_is_drawn_without_one_picture() {
    let folder = TempDir::new().unwrap();
    let red = image::RgbImage::from_pixel(64, 64, image::Rgb([230, 0, 0]));
    red.save(folder.path().join("red.png")).unwrap();
    let drawn = |name: &str, signs: &str| {
        let script = format!(
            "local white = ka.material('white', {{ tint = '#e0e0e0' }})
return ka.model({{ version = 1, make = function()
local block = ka.box(1, 1, 1):paint(white){signs}
return ka.part('block', {{ block }})
end }})"
        );
        fs::write(folder.path().join("block.kasset"), script).unwrap();
        let mut args = vec!["render", "block.kasset", "--driver", "software"];
        args.extend(["--size", "128x128", "--output", name]);
        done(&run(folder.path(), &args));
        picture(&folder.path().join(name))
    };
    let red_pixels = |picture: &Picture| {
        let pixels = picture.rgba.as_chunks::<4>().0.iter();
        pixels
            .filter(|&&[r, g, b, _]| r > 120 && g < 60 && b < 60)
            .count()
    };
    let lay = |way: &str| format!(":sign('./red.png', {{ {way} }}, {{ {way} }}, 0.8)");
    let signs = [
        "0, 0, 0.5",
        "0.5, 0, 0",
        "0, 0.5, 0",
        "-0.5, 0, 0",
        "0, 0, -0.5",
    ]
    .map(lay);
    let without = drawn("without.png", "");
    let with = drawn("with.png", &signs.concat());
    assert_eq!(red_pixels(&without), 0);
    assert!(red_pixels(&with) > 128 * 128 / 20, "{}", red_pixels(&with));
}

#[test]
fn a_script_is_drawn_beside_what_it_was_with_other_settings() {
    let folder = TempDir::new().unwrap();
    fs::write(folder.path().join("stool.kasset"), STOOL).unwrap();
    let drawn = |more: &[&str]| {
        let mut args = vec!["render", "stool.kasset", "--driver", "software", "--json"];
        args.extend(["--view", "front", "--size", "256x128", "--force"]);
        args.extend(["--set", "width=0.8", "--beside", "stool.kasset"]);
        args.extend(more);
        let output = run(folder.path(), &args);
        done(&output);
        let both = picture(&folder.path().join("stool.png"));
        let halves = [(0, 128), (128, 256)].map(|(from, to)| red_part(&columns(&both, from, to)));
        (halves, document(&output))
    };
    // As it is written, then with a setting of its own.
    for (more, width) in [(&[][..], 0.4), (&["--other-set", "width=0.6"][..], 0.6)] {
        let ([(own, foot), (theirs, other_foot)], said) = drawn(more);
        let expected = own as f64 * width / 0.8;
        // The edge of each side may be in a pixel or in the next one.
        assert!(
            (theirs as f64 - expected).abs() <= 2.0,
            "{theirs} columns for {width} m, and {own} for 0.8 m"
        );
        assert!(own > 64, "{own}: it is framed in its half");
        assert!(foot.abs_diff(other_foot) <= 1, "{foot} and {other_foot}");

        let other = &said["other"];
        for (model, value) in [(&said, 0.8), (other, width)] {
            assert_eq!(model["model"], "stool.kasset");
            assert_eq!(model["variant"], Value::Null);
            assert_eq!(model["settings"][0]["name"], "width");
            assert_eq!(model["settings"][0]["value"], value);
        }
        assert_eq!(
            (&other["way"], &other["at"]),
            (&json!("beside"), &Value::Null)
        );
    }
}

#[test]
fn each_of_two_models_wears_its_own_variant() {
    let (folder, home) = (cube(), TempDir::new().unwrap());
    let from = folder.path();
    let (variants, model) = variants_of(from);
    for (name, color) in [("Blue", BLUE_TINT), ("Green", GREEN_TINT)] {
        let changes = tinted(Target::Model, color);
        variants.keep(&model, name, &changes).unwrap();
    }
    let drawn = |more: &[&str]| {
        let args = [
            &["--variant", "Blue", "--beside", "cube.gltf", "--json"][..],
            more,
        ]
        .concat();
        let output = render_in(from, &home, &args);
        done(&output);
        let both = picture(&from.join("a.png"));
        let halves = [(0, 64), (64, 128)].map(|(from, to)| faces(&columns(&both, from, to)));
        (halves, document(&output))
    };
    let ([own, theirs], said) = drawn(&["--other-variant", "Green"]);
    assert_eq!((own, theirs), (vec!["blue"], vec!["green"]));
    assert_eq!(said["variant"]["name"], "Blue");
    assert_eq!(said["other"]["variant"]["name"], "Green");
    // What the first one wears is not for the other.
    let ([own, theirs], said) = drawn(&[]);
    assert_eq!((own, theirs), (vec!["blue"], vec!["blue", "green", "red"]));
    assert_eq!(said["other"]["variant"], Value::Null);
}

#[test]
fn what_does_not_go_with_two_models_is_refused() {
    let folder = cube_and_box();
    let before = fs::read_dir(folder.path()).unwrap().count();
    let wrong: &[(&[&str], &str)] = &[
        (&["--at", "0.5"], "--at goes with --curtain"),
        (
            &["--beside", "box.gltf", "--at", "0.5"],
            "--at goes with --curtain",
        ),
        (&["--curtain", "box.gltf", "--at", "1.1"], "from 0 to 1"),
        (&["--curtain", "box.gltf", "--at", "-0.1"], "from 0 to 1"),
        (&["--curtain", "box.gltf", "--at", "nan"], "from 0 to 1"),
        (
            &["--other-variant", "Blue"],
            "go with --beside or --curtain",
        ),
        (&["--other-set", "a=1"], "go with --beside or --curtain"),
        (
            &["--beside", "box.gltf", "--curtain", "box.gltf"],
            "cannot be used with",
        ),
        (
            &["--beside", "box.gltf", "--with-reference"],
            "cannot be used with",
        ),
        (
            &["--beside", "box.gltf", "--other-set", "a=1"],
            "--other-set goes with a script",
        ),
    ];
    for (more, why) in wrong {
        let output = render(folder.path(), more);
        let said = text(&output.stderr);
        assert_eq!(output.status.code(), Some(2), "{more:?}: {said}");
        assert!(said.contains(why), "{more:?}: {said}");
    }
    assert_eq!(fs::read_dir(folder.path()).unwrap().count(), before);
}

#[test]
fn a_picture_of_the_other_model_is_never_written_over() {
    let folder = cube();
    let path = folder.path().join("skin.png");
    fs::copy(demo().join("textures/fabric_basecolor.png"), &path).unwrap();
    let other = gltf(
        json!([{"name": "box", "mesh": 0}]),
        json!({
            "images": [{"uri": "skin.png"}],
            "textures": [{"source": 0}],
            "materials": [{"pbrMetallicRoughness": {"baseColorTexture": {"index": 0}}}],
            "meshes": [{"primitives": [{"attributes": {"POSITION": 0}, "material": 0}]}],
        }),
    );
    fs::write(folder.path().join("box.gltf"), other).unwrap();
    let before = fs::read(&path).unwrap();
    let args = ["--beside", "box.gltf", "--output", "skin.png", "--force"];
    let output = render(folder.path(), &args);
    let said = text(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "{said}");
    assert!(said.contains("part of the model"), "{said}");
    assert_eq!(fs::read(&path).unwrap(), before);
}

/// A room of six boxes, closed, with a table in it. All of it is of one grey.
const ROOM: &str = "local grey = ka.material('plaster', { tint = '#cccccc', roughness = 0.9 })
local function slab(width, height, depth, x, y, z)
return ka.box(width, height, depth):move(x, y, z):paint(grey)
end
return ka.model({ version = 1, make = function()
return ka.part('room', {
ka.part('shell', {
slab(4.2, 0.1, 4.2, 0, -0.05, 0), slab(4.2, 0.1, 4.2, 0, 2.55, 0),
slab(0.1, 2.5, 4.2, -2.05, 1.25, 0), slab(0.1, 2.5, 4.2, 2.05, 1.25, 0),
slab(4, 2.5, 0.1, 0, 1.25, -2.05), slab(4, 2.5, 0.1, 0, 1.25, 2.05),
}),
ka.part('table', {
slab(1, 0.1, 0.6, 0, 0.7, -1),
slab(0.06, 0.65, 0.06, -0.4, 0.325, -1.2), slab(0.06, 0.65, 0.06, 0.4, 0.325, -1.2),
slab(0.06, 0.65, 0.06, -0.4, 0.325, -0.8), slab(0.06, 0.65, 0.06, 0.4, 0.325, -0.8),
}),
})
end })";

#[test]
fn the_inside_of_a_room_can_be_read() {
    let folder = TempDir::new().unwrap();
    fs::write(folder.path().join("room.kasset"), ROOM).unwrap();
    // Someone who stands in it, with the table before them.
    let eye = [0.0, 1.2, 1.5];
    let camera = r#"{"target":[0,1.2,0],"yaw":0,"pitch":0,"distance":1.5,"field_of_view":90}"#;
    // The top of the table, its edge, the floor, the wall at the left, the one behind and the ceiling.
    let places: [[f32; 3]; 6] = [
        [0.0, 0.75, -1.0],
        [0.0, 0.7, -0.7],
        [1.0, 0.0, -1.2],
        [-2.0, 0.3, -1.0],
        [1.2, 0.3, -2.0],
        [0.0, 2.5, -1.0],
    ];
    let seen = |name: &str, more: &[&str]| {
        let mut args = vec!["render", "room.kasset", "--driver", "software"];
        args.extend(["--camera", camera, "--size", "256x256", "--output", name]);
        args.extend(more);
        done(&run(folder.path(), &args));
        let picture = picture(&folder.path().join(name));
        // The mean of nine pixels around each.
        places.map(|place| {
            let [across, above, back] = [0, 1, 2].map(|axis: usize| place[axis] - eye[axis]);
            let at = [128.0 - across / back * 128.0, 128.0 + above / back * 128.0];
            let [x, y] = at.map(|at| at as usize);
            let nine = (0..9).map(|near| {
                let at = (y + near / 3 - 1) * 256 + x + near % 3 - 1;
                f32::from(picture.rgba[at * 4 + 1])
            });
            nine.sum::<f32>() / 9.0
        })
    };
    let usual = seen("usual.png", &[]);
    let inside = seen("inside.png", &["--light", "inside"]);
    println!("in the usual light: {usual:?}\nin the one of the inside: {inside:?}");
    let mean = |light: &[f32; 6]| light.iter().sum::<f32>() / 6.0;
    assert!(mean(&inside) > mean(&usual) + 40.0, "{usual:?} {inside:?}");
    // Neither dark, nor white.
    assert!(
        inside.iter().all(|light| (110.0..245.0).contains(light)),
        "{inside:?}"
    );
    // What is seen against another thing is not as light as it.
    let [top, edge, floor, left, behind, ceiling] = inside;
    for (what, one, other) in [
        ("the top of the table and the floor", top, floor),
        ("the top of the table and its edge", top, edge),
        ("the edge of the table and the floor", edge, floor),
        ("the floor and the wall at the left", floor, left),
        ("the floor and the wall behind", floor, behind),
        ("the two walls", left, behind),
        ("the wall at the left and the ceiling", left, ceiling),
    ] {
        assert!((one - other).abs() >= 4.0, "{what}: {one} and {other}");
    }
}

#[test]
fn a_render_from_a_kept_view_has_its_light() {
    let folder = cube();
    let views = folder.path().join("kassets/views");
    fs::create_dir_all(&views).unwrap();
    let keep = |light: &str| {
        let numbers = "height = 1.2\ndistance = 2.5\nfov = 50\ndirection = 35\n";
        let text = format!("name = \"In the room\"\n{numbers}{light}");
        fs::write(views.join("room.toml"), text).unwrap();
    };
    let drawn = |args: &[&str]| {
        let args = [args, &["--output", "a.png", "--force"]].concat();
        done(&render(folder.path(), &args));
        picture(&folder.path().join("a.png"))
    };
    let kept = ["--view", "In the room"];
    keep("");
    let usual = drawn(&kept);
    keep("light = \"inside\"\n");
    let inside = drawn(&kept);
    let difference = Difference::between(&usual, &inside).unwrap();
    assert!(!difference.is_tolerated(), "the light is not the one kept");

    let numbers = ["--view", "eye-level", "--eye-height", "1.2"];
    let numbers = [&numbers[..], &["--distance", "2.5", "--fov", "50"]].concat();
    assert!(drawn(&[&numbers[..], &["--light", "inside"]].concat()) == inside);
    // What the command says goes over the view.
    assert!(drawn(&[&kept[..], &["--light", "-42,50"]].concat()) == usual);
    // A light of a later Kassets is no reason to lose the view.
    keep("light = \"dusk\"\n");
    assert!(drawn(&kept) == usual);
}

/// A green block with an image on five faces, red on its left half and not there at all on its
/// right one, drawn by the script and by its export. `asked` is what `ka.model` is given of one
/// picture. With the pixels of the two pictures that are not alike.
fn signed_and_exported(asked: &str) -> (Picture, Picture, usize) {
    let folder = TempDir::new().unwrap();
    fs::write(folder.path().join("kassets.toml"), "").unwrap();
    let half = image::RgbaImage::from_fn(64, 64, |x, _| match x < 32 {
        true => image::Rgba([230, 0, 0, 255]),
        false => image::Rgba([0, 0, 0, 0]),
    });
    half.save(folder.path().join("half.png")).unwrap();
    let lay = |way: &str| format!(":sign('./half.png', {{ {way} }}, {{ {way} }}, 0.8)");
    let ways = [
        "0, 0, 0.5",
        "0.5, 0, 0",
        "0, 0.5, 0",
        "-0.5, 0, 0",
        "0, 0, -0.5",
    ];
    let signs = ways.map(lay).concat();
    let script = format!(
        "local green = ka.material('green', {{ tint = '#30a030', roughness = 1 }})
return ka.model({{ version = 1, {asked}make = function()
local block = ka.box(1, 1, 1):paint(green){signs}
return ka.part('block', {{ block }})
end }})"
    );
    fs::write(folder.path().join("block.kasset"), script).unwrap();
    done(&run(
        folder.path(),
        &["export", "block.kasset", "--to", "block.glb"],
    ));
    let drawn = |model: &str, name: &str| {
        let mut args = vec!["render", model, "--driver", "software"];
        args.extend(["--size", "128x128", "--output", name]);
        done(&run(folder.path(), &args));
        picture(&folder.path().join(name))
    };
    let script = drawn("block.kasset", "script.png");
    let exported = drawn("block.glb", "exported.png");
    let pixels = |picture: &Picture| picture.rgba.as_chunks::<4>().0.to_vec();
    let both = pixels(&script).into_iter().zip(pixels(&exported));
    let apart = both.filter(|(one, other)| (0..3).any(|at| one[at].abs_diff(other[at]) > 32));
    let apart = apart.count();
    (script, exported, apart)
}

/// The pixels of a picture that are red, and those that are dark.
fn red_and_dark(picture: &Picture) -> (usize, usize) {
    let pixels = picture.rgba.as_chunks::<4>().0.iter();
    let red = pixels
        .clone()
        .filter(|&&[r, g, b, _]| r > 120 && g < 60 && b < 60);
    let dark = pixels.filter(|&&[r, g, b, _]| r.max(g).max(b) < 40);
    (red.count(), dark.count())
}

/// Where the image is not there, the green under it is drawn, as the export paints it.
#[test]
fn a_sign_of_one_picture_shows_what_is_under_it_before_the_export() {
    let (script, exported, apart) = signed_and_exported("picture = { density = 64 }, ");
    assert!(apart < 128 * 128 / 50, "{apart} pixels are not alike");
    let (red, dark) = red_and_dark(&script);
    assert!(red > 128 * 128 / 40, "{red} red pixels");
    assert_eq!(red_and_dark(&exported).1, dark);
    // Nothing is darker than without the signs.
    assert!(
        dark <= red_and_dark(&unsigned()).1 + 16,
        "{dark} dark pixels"
    );
}

/// The same block without its signs, as the script draws it.
fn unsigned() -> Picture {
    let folder = TempDir::new().unwrap();
    let script = "local green = ka.material('green', { tint = '#30a030', roughness = 1 })
return ka.model({ version = 1, make = function()
return ka.part('block', { ka.box(1, 1, 1):paint(green) })
end })";
    fs::write(folder.path().join("block.kasset"), script).unwrap();
    let mut args = vec!["render", "block.kasset", "--driver", "software"];
    args.extend(["--size", "128x128", "--output", "plain.png"]);
    done(&run(folder.path(), &args));
    picture(&folder.path().join("plain.png"))
}

/// Without one picture, the image hides all that is under it, black where it is not there, in the
/// export too.
#[test]
fn a_sign_without_one_picture_is_drawn_as_it_is_exported() {
    let (script, _, apart) = signed_and_exported("");
    assert!(apart < 128 * 128 / 50, "{apart} pixels are not alike");
    let (red, dark) = red_and_dark(&script);
    assert!(red > 128 * 128 / 40, "{red} red pixels");
    let unsigned = red_and_dark(&unsigned()).1;
    assert!(dark > unsigned + 128 * 128 / 40, "{dark} dark pixels");
}
