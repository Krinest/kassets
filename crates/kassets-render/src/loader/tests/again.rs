//! What a run takes of the one before, and what is found once in a run: by count, never by a time.

use std::io::Cursor;

use kassets_core::facts::size;
use kassets_core::model::Bounds;
use kassets_core::trust::Trust;

use super::*;
use crate::Scene;

/// Readings that share what they decoded, as those of a loader do, without its threads.
struct Runs {
    _home: TempDir,
    folder: Folder,
    scripts: Scripts,
    decoded: Decoded,
}

impl Runs {
    /// A project that is trusted.
    fn new(files: &[(&str, &[u8])]) -> Self {
        let home = tempfile::tempdir().unwrap();
        let project = home.path().join("project");
        fs::create_dir(&project).unwrap();
        let state = home.path().join("state");
        let trust = Trust::of(Some(state.as_os_str()), Some(home.path().as_os_str()));
        let runs = Self {
            folder: Folder::open(&project).unwrap(),
            _home: home,
            scripts: Scripts::new(trust),
            decoded: Decoded::default(),
        };
        let asked = runs.scripts.ask(&runs.folder).err();
        runs.scripts
            .trust(&asked.expect("nobody was asked"))
            .unwrap();
        for (name, bytes) in files {
            runs.write(name, bytes);
        }
        runs
    }

    fn write(&self, name: &str, bytes: &[u8]) {
        fs::write(self.folder.root().join(name), bytes).unwrap();
        // The next reading must not take it for one that changed meanwhile.
        thread::sleep(Duration::from_millis(50));
    }

    /// As a model that is looked at.
    fn read(&self, name: &str, with: &With) -> Ready {
        let path = self.folder.root().join(name);
        let limits = Limits::default();
        let asked = Asked {
            waits: true,
            ..Asked::default()
        };
        let as_said = project::size_of(&self.folder, &path);
        let read = read(
            (Who::Looked, &self.folder, &path),
            (&limits, &self.scripts, &self.decoded),
            (&as_said, with, &|| false, asked),
            &mut Sources::default(),
            &|| true,
        );
        let read = read.expect("it is wanted");
        read.unwrap_or_else(|error| panic!("{error}"))
    }
}

fn opened(degrees: f64) -> With {
    let mut with = With::default();
    (with.kept).put("open", Some(Value::Number(degrees)), &["open"]);
    with
}

fn bits(bounds: Option<Bounds>) -> [[u32; 3]; 2] {
    let bounds = bounds.expect("it shows something");
    [bounds.min, bounds.max].map(|corner| corner.to_array().map(f32::to_bits))
}

/// A lamp that turns in a yard, where six posts stand and a crate leans.
const YARD: &str = "return ka.model({ version = 1,
    settings = { ka.angle('open', 30, { min = 0, max = 90 }) },
    make = function(s)
        local post = ka.part('post', { ka.box(0.1, 1.5, 0.1):move(0, 0.75, 0) })
        local lamp = ka.part('lamp', { ka.box(0.4, 0.2, 0.3, { round = 0.02 }):move(9, 1.4, 0) })
        local crate = ka.part('crate', { ka.box(0.5, 0.5, 0.5) })
        local all = { lamp:turn('y', s.open), crate:turn('y', 20):move(0, 0.25, 2) }
        for at = 1, 6 do
            table.insert(all, post:named('post_' .. at):move(at, 0, 0))
        end
        return ka.part('yard', all)
    end })";

#[test]
fn the_box_of_a_model_is_found_once_and_is_exact() {
    let runs = Runs::new(&[("yard.kasset", YARD.as_bytes())]);
    // The box of each of the three meshes, then that of the lamp and of the crate where they are: those of
    // the posts are the one of their mesh, moved. The next runs find that of the lamp again, and no other.
    for (degrees, found) in [(30.0, 5), (50.0, 6), (70.0, 7), (50.0, 7)] {
        let ready = runs.read("yard.kasset", &opened(degrees));
        assert_eq!(ready.model.meshes.len(), 3);
        assert_eq!(runs.decoded.counts()[0], found, "at {degrees}");
        let exact = ready.model.bounds();
        assert_eq!(bits(ready.prepared.bounds), bits(exact), "at {degrees}");
        let said = exact.map(|bounds| size(bounds.size()));
        assert_eq!(ready.facts.size_m, said, "at {degrees}");
    }
}

#[test]
fn what_was_checked_of_a_shape_serves_the_next_run() {
    let runs = Runs::new(&[("yard.kasset", YARD.as_bytes())]);
    let judged = |degrees: f64| {
        let ready = runs.read("yard.kasset", &opened(degrees));
        let judging = ready.judging.expect("it is looked at");
        judging.judge(&|| true).expect("it is wanted");
        runs.decoded.meshes().looked()
    };
    // Each of the three meshes twice, then none of them: only the lamp turned.
    assert_eq!(judged(30.0), 6);
    assert_eq!(judged(50.0), 6);
}

#[test]
fn what_was_found_of_the_parts_serves_the_next_run() {
    let runs = Runs::new(&[("yard.kasset", YARD.as_bytes())]);
    let judged = |degrees: f64| {
        let ready = runs.read("yard.kasset", &opened(degrees));
        let judging = ready.judging.as_ref().expect("it is looked at");
        judging.judge(&|| true).expect("it is wanted");
        (ready, runs.decoded.parts().looked().pictures)
    };
    // The post, the lamp and the crate, once for what is said and for what is measured, then the lamp alone.
    let first = judged(30.0);
    assert_eq!(first.1, 3);
    let second = judged(50.0);
    assert_eq!(second.1, 4);
    assert!(runs.decoded.parts().bytes() > 0);
    // It leaves with the last of them.
    drop(first);
    assert!(runs.decoded.parts().bytes() > 0);
    drop(second);
    assert_eq!(runs.decoded.parts().bytes(), 0);
}

#[test]
fn nothing_is_kept_of_the_parts_of_a_file() {
    let demo = Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../assets/demo");
    let chair = fs::read(demo.join("chair_simple.glb")).unwrap();
    let runs = Runs::new(&[("chair.glb", chair.as_slice())]);
    let ready = runs.read("chair.glb", &With::default());
    let judging = ready.judging.as_ref().expect("it is looked at");
    judging.judge(&|| true).expect("it is wanted");
    assert!(judging.parts.is_none());
    assert_eq!(runs.decoded.meshes().looked(), 0);
}

#[test]
fn the_number_of_a_shape_is_found_once() {
    let runs = Runs::new(&[("yard.kasset", YARD.as_bytes())]);
    // The run found them as it made the meshes, and nobody looks for them again.
    let [first, second] = [30.0, 50.0].map(|at| runs.read("yard.kasset", &opened(at)));
    assert_eq!(runs.decoded.counts()[1], 0);
    // They are those that the shapes are known by.
    let shapes = first.prepared.shapes.iter().zip(&*second.prepared.shapes);
    assert_eq!(first.prepared.shapes.len(), 3);
    for (one, other) in shapes {
        assert!(Arc::ptr_eq(one, other), "laid out again");
    }

    // Nobody gives those of a file: each is found once.
    let demo = Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../assets/demo");
    runs.write(
        "chair.glb",
        &fs::read(demo.join("chair_simple.glb")).unwrap(),
    );
    let chair = runs.read("chair.glb", &With::default());
    let meshes = chair.model.meshes.iter();
    let shown = meshes.filter(|mesh| mesh.triangle_count() > 0).count();
    assert!(shown > 0);
    assert_eq!(runs.decoded.counts()[1], shown as u64);
}

#[test]
fn the_pictures_of_a_file_are_held_once() {
    let demo = Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../assets/demo");
    let chair = fs::read(demo.join("chair.glb")).unwrap();
    let runs = Runs::new(&[("chair.glb", chair.as_slice())]);
    let ready = runs.read("chair.glb", &With::default());
    let inside = ready
        .model
        .textures
        .iter()
        .filter_map(|it| match &it.source {
            TextureSource::Embedded(bytes) => Some(bytes),
            TextureSource::File(_) | TextureSource::Missing(_) => None,
        });
    let inside: Vec<_> = inside.collect();
    assert!(!inside.is_empty());
    for bytes in inside {
        let mut pictures = ready.prepared.pictures.iter();
        assert!(pictures.any(|it| it.shares(bytes)), "a picture is copied");
    }
    // They are counted with what is prepared, and once.
    let mut bare = Model::clone(&ready.model);
    bare.textures = Vec::new();
    let held = [&*ready.model, &bare].map(|model| held_by(model, &ready.prepared));
    assert_eq!(held[0], held[1]);
}

/// The bytes that the picture has in the file beside the stool, those that it does not use too.
const PICTURE: usize = 1024;

/// The [stool](STOOL) with its picture inside, which is in the file beside it.
fn stool_with_its_picture() -> String {
    let last = r#"{ "buffer": 0, "byteOffset": 80, "byteLength": 24 }"#;
    let picture = format!(r#"{{ "buffer": 0, "byteOffset": 104, "byteLength": {PICTURE} }}"#);
    let whole = format!(r#""byteLength": {}, "uri""#, 104 + PICTURE);
    STOOL
        .replace(
            r#""uri": "wood.png""#,
            r#""bufferView": 3, "mimeType": "image/png""#,
        )
        .replace(last, &format!("{last}, {picture}"))
        .replace(r#""byteLength": 104, "uri""#, &whole)
}

/// What is beside it, with a picture of one colour.
fn beside_the_stool(colour: [u8; 3]) -> Vec<u8> {
    let mut picture = Cursor::new(Vec::new());
    image::RgbImage::from_pixel(16, 16, image::Rgb(colour))
        .write_to(&mut picture, image::ImageFormat::Png)
        .unwrap();
    let mut picture = picture.into_inner();
    assert!(picture.len() <= PICTURE);
    picture.resize(PICTURE, 0);
    [square(), picture].concat()
}

const PLACED: &str = "local stool = ka.file('./stool.gltf')
return ka.model({ version = 1,
    settings = { ka.angle('open', 0, { min = 0, max = 90 }) },
    make = function(s)
        local crate = ka.part('crate', { ka.box(0.5, 0.5, 0.5) })
        return ka.part('yard', { crate, stool:make():turn('y', s.open) })
    end })";

#[test]
fn a_picture_inside_a_placed_file_is_not_decoded_again() {
    let runs = Runs::new(&[
        ("yard.kasset", PLACED.as_bytes()),
        ("stool.gltf", stool_with_its_picture().as_bytes()),
        ("stool.bin", beside_the_stool([200, 40, 30]).as_slice()),
    ]);
    let gpu = Gpu::open(Driver::Software).expect("the tests need lavapipe");
    let renderer = Renderer::new(&gpu.device, &gpu.queue, COLOR_FORMAT).unwrap();
    let common = &renderer.common;
    let read = |degrees: f64| {
        let ready = runs.read("yard.kasset", &opened(degrees));
        assert!(ready.prepared.findings.is_empty());
        let scene = Scene::new(common, &ready.prepared, 16, &|| true);
        // As once they are on the card.
        ready.prepared.let_go();
        (ready, scene.unwrap_or_else(|_| panic!("it is not sent")))
    };
    let decoded = || runs.decoded.counts()[2];

    let mut before = read(0.0);
    assert_eq!(decoded(), 1);
    let sent = common.sent().count;
    for degrees in [10.0, 20.0, 30.0] {
        let now = read(degrees);
        assert_eq!(decoded(), 1, "decoded again, at {degrees}");
        let count = common.sent().count;
        assert_eq!(count, sent, "sent again, at {degrees}");
        mem::replace(&mut before, now).1.free();
    }

    // The file that is placed is the same, and what it was read from is not.
    runs.write("stool.bin", &beside_the_stool([30, 40, 200]));
    let now = read(40.0);
    assert_eq!(decoded(), 2);
    assert_eq!(common.sent().count, sent + 1);

    // It leaves with the last model that has it.
    for (ready, scene) in [before, now] {
        scene.free();
        drop(ready);
    }
    read(40.0).1.free();
    assert_eq!(decoded(), 3);
}
