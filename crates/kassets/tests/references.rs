//! `ka references`, and `ka render` with one, through the real binary. The pictures are made here.

#[allow(dead_code)]
mod common;

use std::fs;
use std::io::Cursor;
use std::path::PathBuf;
use std::process::Output;

use image::{ImageFormat, Rgb, RgbImage};
use serde_json::{Value, json};
use tempfile::TempDir;

use common::{document, gltf, run, text};

/// A camera as a hand leaves it: no number of it is round.
const CAMERA: &str = r#"{"target":[0.31,0.4123,0.017],"yaw":-32.71,"pitch":11.3,"distance":2.4517,"field_of_view":41.7}"#;
const RED: [u8; 3] = [200, 30, 40];

/// `project/seats/chair.gltf`, a triangle of 1 m, in a project that has nothing of Kassets yet but its
/// `kassets.toml`. The pictures go beside the project.
struct Home(TempDir);

impl Home {
    fn new() -> Self {
        let home = Self(TempDir::new().unwrap());
        fs::create_dir_all(home.path("project/seats")).unwrap();
        fs::write(home.path("project/kassets.toml"), "").unwrap();
        fs::write(home.model(), gltf(json!([{"mesh": 0}]), json!({}))).unwrap();
        home
    }

    fn path(&self, path: &str) -> PathBuf {
        self.0.path().join(path)
    }

    fn model(&self) -> PathBuf {
        self.path("project/seats/chair.gltf")
    }

    fn put(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.path(name);
        fs::write(&path, bytes).unwrap();
        path
    }

    fn run(&self, args: &[&str]) -> Output {
        run(&self.path("project"), args)
    }

    fn said(&self, args: &[&str]) -> String {
        let output = self.run(args);
        let why = text(&output.stderr);
        assert_eq!(output.status.code(), Some(0), "{args:?}: {why}");
        text(&output.stdout)
    }

    fn refused(&self, args: &[&str], code: i32) -> String {
        let output = self.run(args);
        let why = text(&output.stderr);
        assert_eq!(output.status.code(), Some(code), "{args:?}: {why}");
        why
    }

    /// `ka references add` on the chair, from the camera above.
    fn add(&self, picture: &str, more: &[&str]) -> String {
        let args = ["references", "add", "seats/chair.gltf", picture];
        self.said(&[&args[..], &["--camera", CAMERA], more].concat())
    }

    /// `ka render` of the chair, drawn small by the processor: the picture, and what is told of it.
    fn render(&self, more: &[&str]) -> (RgbImage, Vec<u8>, Value) {
        let args = ["render", "seats/chair.gltf", "--driver", "software"];
        let written = ["--size", "128x96", "--force", "--output", "a.png", "--json"];
        let output = self.run(&[&args[..], &written, more].concat());
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        let bytes = fs::read(self.path("project/a.png")).unwrap();
        let picture = image::load_from_memory(&bytes).unwrap().into_rgb8();
        (picture, bytes, document(&output))
    }

    /// What is in `kassets/references`, by name.
    fn files(&self) -> Vec<(String, Vec<u8>)> {
        let Ok(entries) = fs::read_dir(self.path("project/kassets/references")) else {
            return Vec::new();
        };
        let entries = entries.map(|entry| {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_str().unwrap().to_owned();
            (name, fs::read(path).unwrap())
        });
        let mut entries: Vec<_> = entries.collect();
        entries.sort();
        entries
    }
}

fn plain(width: u32, height: u32, color: [u8; 3]) -> RgbImage {
    RgbImage::from_pixel(width, height, Rgb(color))
}

fn bytes(picture: &RgbImage, format: ImageFormat) -> Vec<u8> {
    let mut bytes = Vec::new();
    let into = &mut Cursor::new(&mut bytes);
    picture.write_to(into, format).unwrap();
    bytes
}

/// One whose pixels are not the same, so that its file is not a few bytes.
fn varied(format: ImageFormat) -> Vec<u8> {
    let shade = |x: u32, y: u32| Rgb([(x * 7 + y * 3) as u8, (x * y) as u8, (y * 11) as u8]);
    bytes(&RgbImage::from_fn(64, 48, shade), format)
}

fn near(found: [u8; 3], wanted: [u8; 3]) -> bool {
    let mut both = found.into_iter().zip(wanted);
    both.all(|(a, b)| a.abs_diff(b) <= 1)
}

#[test]
fn a_reference_is_kept_with_its_camera() {
    let home = Home::new();
    home.put("photo.png", &bytes(&plain(8, 4, RED), ImageFormat::Png));
    assert_eq!(home.said(&["references"]), "no reference is kept\n");
    assert!(!home.path("project/kassets").exists());

    let over = "--over --opacity 0.4 --move 0.1,-0.25 --scale 1.5";
    let over: Vec<&str> = over.split(' ').collect();
    let name = ["--name", "From the window"];
    let said = home.add("../photo.png", &[&name[..], &over].concat());
    let files = home.files();
    let [(picture, _), (file, content)] = &files[..] else {
        panic!("{files:?}");
    };
    assert!(file.starts_with("from-the-window-") && file.ends_with(".toml"));
    let content = text(content);
    assert_eq!(
        content,
        format!(
            "version = 1\nname = \"From the window\"\nmodel = \"seats/chair.gltf\"\n\
             picture = \"{picture}\"\n\
             camera = {{ target = [0.31, 0.4123, 0.017], yaw = -32.71, pitch = 11.3, \
             distance = 2.4517, field_of_view = 41.7, model_scale = 1 }}\n\
             place = \"over\"\nopacity = 0.4\nmove = [0.1, -0.25]\nscale = 1.5\n"
        )
    );
    let row = format!("seats/chair.gltf  From the window  {file}  over it at 40 %\n");
    let written = format!("written: kassets/references/{file}\n");
    assert_eq!(said, row.clone() + &written);

    // A model has as many as one wants, each under its own name.
    home.add("../photo.png", &[]);
    let listed = home.said(&["references", "seats/chair.gltf"]);
    assert_eq!(listed.lines().count(), 2, "{listed}");
    assert!(
        listed.contains(&row) && listed.contains("  photo  "),
        "{listed}"
    );
    let told = document(&home.run(&["references", "--json"]));
    let entry = &told["references"][0];
    let camera: Value = serde_json::from_str(CAMERA).unwrap();
    assert_eq!(entry["name"], "From the window");
    for (key, value) in camera.as_object().unwrap() {
        let found = &entry["camera"][key];
        assert_eq!(found.to_string(), value.to_string(), "{key}");
    }
    let args = [
        "references",
        "add",
        "seats/chair.gltf",
        "../photo.png",
        "--name",
        "PHOTO",
    ];
    assert!(home.refused(&args, 2).contains("already"));

    // A rename changes a line, and neither of the two names on the disk.
    home.said(&["references", "rename", file, "Window"]);
    let renamed = content.replace("From the window", "Window");
    let after = home.files();
    assert!(after.contains(&(file.clone(), renamed.into_bytes())));
    assert_eq!(after.len(), 4);

    // One whose model is gone is said, and kept.
    fs::rename(home.model(), home.path("project/seats/other.gltf")).unwrap();
    let listed = home.said(&["references"]);
    assert_eq!(listed.matches("the model is not there").count(), 2);
    assert_eq!(home.files(), after);

    // Its picture goes with it.
    home.said(&["references", "delete", "Window"]);
    let left: Vec<String> = home.files().into_iter().map(|(name, _)| name).collect();
    assert_eq!(left.len(), 2, "{left:?}");
    assert!(left.iter().all(|name| name.starts_with("photo-")));
}

#[test]
fn the_picture_is_copied_and_the_original_not_written() {
    let home = Home::new();
    for (name, format, ending) in [
        ("a.png", ImageFormat::Png, ".png"),
        ("b.JPEG", ImageFormat::Jpeg, ".jpg"),
        ("c.webp", ImageFormat::WebP, ".webp"),
        // What it is counts, and not how it is called.
        ("d.jpg", ImageFormat::Png, ".png"),
    ] {
        let content = varied(format);
        let path = home.put(name, &content);
        let was = fs::metadata(&path).unwrap().modified().unwrap();
        home.add(&format!("../{name}"), &["--name", name]);
        assert_eq!(fs::read(&path).unwrap(), content);
        assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), was);

        let files = home.files();
        let [(first, _), (second, _)] = &files[..] else {
            panic!("{files:?}");
        };
        // Under the same name as its file, to the byte.
        let stem = |name: &str| name.rsplit_once('.').unwrap().0.to_owned();
        assert_eq!(stem(first), stem(second));
        let copy = files.iter().find(|(name, _)| name.ends_with(ending));
        assert_eq!(copy.expect(name).1, content);

        // The original may go: the copy is what is drawn.
        fs::remove_file(path).unwrap();
        home.render(&["--reference", name, "--with-reference"]);
        home.said(&["references", "delete", name]);
        assert!(home.files().is_empty());
    }
    assert!(!home.path("project/kassets/textures").exists());
}

#[test]
fn a_render_takes_the_camera_of_a_reference() {
    let home = Home::new();
    home.put("photo.png", &bytes(&plain(8, 4, RED), ImageFormat::Png));
    home.add("../photo.png", &[]);
    let (_, expected, told) = home.render(&["--camera", CAMERA]);
    assert_eq!(told["reference"], Value::Null);
    let file = home.files().pop().unwrap().0;
    for given in ["photo", &file] {
        let (_, drawn, said) = home.render(&["--reference", given]);
        assert!(drawn == expected, "{given}");
        assert_eq!(said["camera"], told["camera"]);
        assert_eq!(said["reference"], json!({"name": "photo", "file": file}));
    }
    // The one of a view is kept as `render` has it.
    let view = ["--view", "eye-level", "--distance", "2.3", "--fov", "50"];
    let args = ["references", "add", "seats/chair.gltf", "../photo.png"];
    home.said(&[&args[..], &["--name", "Eyes"], &view].concat());
    let (_, expected, _) = home.render(&view);
    assert!(home.render(&["--reference", "Eyes"]).1 == expected);

    let render = ["render", "seats/chair.gltf", "--output", "b.png"];
    for wrong in [
        &["--reference", "photo", "--view", "front"][..],
        &["--reference", "photo", "--camera", CAMERA],
        &["--reference", "photo", "--fov", "50"],
        &["--with-reference"],
        &["--reference", "gone"],
    ] {
        home.refused(&[&render[..], wrong].concat(), 2);
    }
    assert!(!home.path("project/b.png").exists());
    // The picture of a reference is no place for a render.
    let picture = format!("kassets/references/{}", home.files()[0].0);
    let onto = ["--output", &picture, "--force", "--reference", "Eyes"];
    let render = ["render", "seats/chair.gltf"];
    let onto = [&render[..], &onto, &["--with-reference"]].concat();
    home.refused(&onto, 2);
}

/// How far a rendered model is looked at from.
fn distance(told: &Value) -> f64 {
    told["camera"]["distance"].as_f64().unwrap()
}

#[test]
fn a_reference_lies_on_a_corrected_model() {
    let home = Home::new();
    home.put("photo.png", &bytes(&plain(8, 4, RED), ImageFormat::Png));
    home.add("../photo.png", &[]);
    let by = ["--reference", "photo"];
    let (before, _, _) = home.render(&by);
    let files = home.files();

    let rules = "[scale]\n\"seats/chair.gltf\" = 100\n";
    home.put("project/kassets.toml", rules.as_bytes());
    let (after, _, told) = home.render(&by);
    assert!((distance(&told) - 245.17).abs() < 1e-3, "{told}");
    // The chair is where it was in the picture, but for what is drawn in metres.
    let both = before.pixels().zip(after.pixels());
    let moved = both.filter(|(a, b)| a.0.iter().zip(b.0).any(|(a, b)| a.abs_diff(b) > 24));
    let moved = moved.count();
    assert!(moved * 50 < before.pixels().len(), "{moved} pixels");
    // The list gives the camera that is used, and what is kept is not written again.
    let listed = document(&home.run(&["references", "--json"]));
    assert_eq!(listed["references"][0]["camera"], told["camera"]);
    assert_eq!(home.files(), files);
}

#[test]
fn taking_the_correction_back_gives_the_same_place() {
    let home = Home::new();
    home.put("photo.png", &bytes(&plain(8, 4, RED), ImageFormat::Png));
    home.add("../photo.png", &[]);
    let (_, before, _) = home.render(&["--reference", "photo"]);
    let rules = "[scale]\n\"seats/\" = 100\n";
    home.put("project/kassets.toml", rules.as_bytes());
    // One that is kept meanwhile is for the size of then.
    home.add("../photo.png", &["--name", "Far"]);
    let (_, _, told) = home.render(&["--reference", "Far"]);
    assert!((distance(&told) - 2.4517).abs() < 1e-6, "{told}");

    // One that is kept while nothing says the size does not say it either.
    home.put("project/kassets.toml", b"scale = 1\n");
    home.add("../photo.png", &["--name", "Unknown"]);
    let has_no_size = |(name, text): (String, Vec<u8>)| {
        name.starts_with("unknown") && !common::text(&text).contains("model_scale")
    };
    let files = home
        .files()
        .into_iter()
        .filter(|(name, _)| name.ends_with(".toml"));
    assert_eq!(files.map(has_no_size).filter(|it| *it).count(), 1);

    home.put("project/kassets.toml", b"");
    assert!(home.render(&["--reference", "photo"]).1 == before);
    let (_, _, told) = home.render(&["--reference", "Far"]);
    assert!((distance(&told) - 0.024_517).abs() < 1e-8, "{told}");
}

#[test]
fn a_reference_is_drawn_beside_and_over() {
    let home = Home::new();
    home.put("photo.png", &bytes(&plain(40, 80, RED), ImageFormat::Png));
    home.add("../photo.png", &["--name", "Beside"]);
    let (alone, _, _) = home.render(&["--reference", "Beside"]);
    let (both, _, told) = home.render(&["--reference", "Beside", "--with-reference"]);
    // As high as the render, which keeps the size that was asked for.
    assert_eq!(both.dimensions(), (128 + 48, 96));
    assert_eq!((&told["width"], &told["height"]), (&json!(176), &json!(96)));
    for (x, y, pixel) in both.enumerate_pixels() {
        let wanted = if x < 128 {
            alone.get_pixel(x, y).0
        } else {
            RED
        };
        assert_eq!(pixel.0, wanted, "{x}, {y}");
    }

    // 48 x 96 pixels in the middle, then half as large and moved by a quarter of the height.
    for (name, more, x, y) in [
        ("Over", &[][..], 40..88, 0..96),
        (
            "Moved",
            &["--scale", "0.5", "--move", "0.25,-0.25"],
            76..100,
            0..48,
        ),
    ] {
        let more = [&["--name", name, "--over", "--opacity", "0.25"][..], more].concat();
        home.add("../photo.png", &more);
        let (over, _, _) = home.render(&["--reference", name, "--with-reference"]);
        assert_eq!(over.dimensions(), (128, 96));
        for (at_x, at_y, pixel) in over.enumerate_pixels() {
            let under = alone.get_pixel(at_x, at_y).0;
            let mixed = |channel: usize| {
                let [under, red] = [under[channel], RED[channel]].map(f32::from);
                (under * 0.75 + red * 0.25).round() as u8
            };
            let is_under = x.contains(&at_x) && y.contains(&at_y);
            let wanted = if is_under {
                [mixed(0), mixed(1), mixed(2)]
            } else {
                under
            };
            assert!(
                near(pixel.0, wanted),
                "{name}, {at_x}, {at_y}: {pixel:?}, not {wanted:?}"
            );
        }
    }
}

#[test]
fn a_damaged_picture_is_an_error_that_names_it() {
    let home = Home::new();
    let half = |format| {
        let mut content = varied(format);
        content.truncate(content.len() / 2);
        content
    };
    // A header that says far more pixels than there is memory for.
    let mut enormous = varied(ImageFormat::Png);
    enormous[16..24].copy_from_slice(&[0, 0, 0xea, 0x60, 0, 0, 0xea, 0x60]);
    for (name, content) in [
        ("cut.png", half(ImageFormat::Png)),
        ("cut.jpg", half(ImageFormat::Jpeg)),
        ("cut.webp", half(ImageFormat::WebP)),
        ("enormous.png", enormous),
        ("words.png", b"no picture".to_vec()),
        ("empty.jpg", Vec::new()),
    ] {
        home.put(name, &content);
        let picture = format!("../{name}");
        let why = home.refused(
            &["references", "add", "seats/chair.gltf", &picture, "--json"],
            3,
        );
        assert!(why.contains(name), "{name}: {why}");
        assert!(!home.path("project/kassets").exists(), "{name}");
    }

    // The same for the copy, once something else has written it.
    home.put("photo.jpg", &varied(ImageFormat::Jpeg));
    home.add("../photo.jpg", &[]);
    let copy = home.files()[0].0.clone();
    assert!(copy.ends_with(".jpg"), "{copy}");
    let folder = home.path("project/kassets/references");
    fs::write(folder.join(&copy), half(ImageFormat::Jpeg)).unwrap();
    let render = ["render", "seats/chair.gltf", "--output", "b.png"];
    let reference = ["--reference", "photo", "--with-reference"];
    let why = home.refused(&[&render[..], &reference].concat(), 3);
    assert!(why.contains(&copy), "{why}");
    assert!(!home.path("project/b.png").exists());
    // Its camera is there all the same.
    home.render(&["--reference", "photo"]);
}
