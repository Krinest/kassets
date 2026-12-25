//! What the small pictures of a folder leave in the memory of the machine. This test is alone in its
//! file, so in its process: what another one holds would be counted with it.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use kassets_core::{Folder, Limits, Sources, read_with_sources};
use kassets_render::thumbnails::{Cache, HEIGHT, Made, Maker, WIDTH};
use kassets_render::{Filter, Picture, Prepared, Thumbnail, Thumbnails};

/// Their pictures alone are more than what is allowed in memory.
const MODELS: usize = 240;
/// What the window allows to the pictures that were seen.
const IN_MEMORY: u64 = 96 << 20;
/// What may be left of them all: half of that.
const LEFT: u64 = 48 << 20;
/// Each decodes to 1.4 MB with its smaller levels.
const SIDE: u32 = 512;
const TOO_LONG: Duration = Duration::from_secs(600);
/// What the pictures needed is let go some ten seconds after the last one.
const AT_REST: Duration = Duration::from_secs(60);

/// A square of a metre with a picture for its colour and another for its roughness.
const POST: &str = r#"{
    "asset": { "version": "2.0" },
    "nodes": [{ "name": "post", "mesh": 0 }],
    "meshes": [{ "primitives": [{
        "attributes": { "POSITION": 0, "TEXCOORD_0": 1 }, "indices": 2, "material": 0
    }] }],
    "materials": [{ "name": "wood", "pbrMetallicRoughness": {
        "baseColorTexture": { "index": 0 }, "metallicRoughnessTexture": { "index": 1 }
    } }],
    "textures": [{ "source": 0 }, { "source": 1 }],
    "images": [{ "uri": "colour.png" }, { "uri": "rough.png" }],
    "accessors": [
        { "bufferView": 0, "componentType": 5126, "count": 4, "type": "VEC3" },
        { "bufferView": 1, "componentType": 5126, "count": 4, "type": "VEC2" },
        { "bufferView": 2, "componentType": 5125, "count": 6, "type": "SCALAR" }
    ],
    "bufferViews": [
        { "buffer": 0, "byteOffset": 0, "byteLength": 48 },
        { "buffer": 0, "byteOffset": 48, "byteLength": 32 },
        { "buffer": 0, "byteOffset": 80, "byteLength": 24 }
    ],
    "buffers": [{ "byteLength": 104, "uri": "post.bin" }]
}"#;

/// Reads and prepares a model as the window does. Only the card is left out, which would draw for
/// minutes without one: the picture is of one grey.
struct Making(Arc<AtomicUsize>);

impl Maker for Making {
    fn make(&mut self, folder: &Folder, path: &Path, _: Filter, _: &dyn Fn() -> bool) -> Made {
        let (limits, mut sources) = (Limits::default(), Sources::default());
        let reading = read_with_sources(folder, path, &limits, &mut sources).unwrap();
        let prepared = Prepared::new(folder, &reading.model, &limits);
        assert!(prepared.findings.is_empty(), "{:?}", prepared.findings);
        self.0.fetch_add(1, Ordering::Relaxed);
        let picture = Picture {
            width: WIDTH,
            height: HEIGHT,
            rgba: vec![120; (WIDTH * HEIGHT * 4) as usize],
        };
        Made::Right(Thumbnail::Picture(Arc::new(picture)), None, sources)
    }
}

/// The memory of the machine that this process has.
fn held() -> u64 {
    let status = fs::read_to_string("/proc/self/status").unwrap();
    let line = status.lines().find_map(|line| line.strip_prefix("VmRSS:"));
    let kilobytes = line.unwrap().trim().trim_end_matches(" kB");
    kilobytes.parse::<u64>().unwrap() << 10
}

fn posts(home: &Path) -> Vec<PathBuf> {
    for (name, blue) in [("colour.png", 40), ("rough.png", 200)] {
        let pixel = |x: u32, y: u32| image::Rgb([(x % 256) as u8, (y % 256) as u8, blue]);
        let picture = image::RgbImage::from_fn(SIDE, SIDE, pixel);
        picture.save(home.join(name)).unwrap();
    }
    let corners = [
        0.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0, 0.0,
    ];
    let places = [0.0_f32, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0];
    let floats = corners.iter().chain(&places);
    let mut bytes: Vec<u8> = floats.flat_map(|value| value.to_le_bytes()).collect();
    bytes.extend(
        [0_u32, 1, 2, 0, 2, 3]
            .iter()
            .flat_map(|at| at.to_le_bytes()),
    );
    fs::write(home.join("post.bin"), bytes).unwrap();
    let models = (0..MODELS).map(|index| home.join(format!("post {index}.gltf")));
    let models: Vec<PathBuf> = models.collect();
    for model in &models {
        fs::write(model, POST).unwrap();
    }
    models
}

#[test]
fn the_memory_goes_down_after_the_pictures_of_a_folder() {
    let home = tempfile::tempdir().unwrap();
    let opened = home.path().join("models");
    fs::create_dir(&opened).unwrap();
    let folder = Folder::open(&opened).unwrap();
    let models = posts(folder.root());
    // Read just after they were written, it would not be known which ones were read.
    thread::sleep(Duration::from_millis(50));

    let made = Arc::new(AtomicUsize::new(0));
    // What the first one brings with it stays, whatever comes next.
    Making(Arc::default()).make(&folder, &models[0], Filter::Smooth, &|| true);
    let before = held();
    let cache = Cache::new(home.path().join("cache"), 512 << 20, SystemTime::now);
    let maker = Making(made.clone());
    let thumbnails = Thumbnails::with_maker(Some(cache), IN_MEMORY, maker, || {}).unwrap();
    thumbnails.open(&folder);
    // A few are in sight, as over a small model.
    thumbnails.in_sight(&models[..4]);
    thumbnails.in_folder(&models);
    let start = Instant::now();
    let mut most = 0;
    while made.load(Ordering::Relaxed) < MODELS {
        assert!(start.elapsed() < TOO_LONG, "the pictures are not made");
        most = most.max(held());
        thread::sleep(Duration::from_millis(20));
    }

    let start = Instant::now();
    let mut left = held().saturating_sub(before);
    while left > LEFT && start.elapsed() < AT_REST {
        thread::sleep(Duration::from_millis(250));
        left = held().saturating_sub(before);
    }
    let in_mb = |bytes: u64| bytes / 1_000_000;
    println!(
        "{} MB before, {} MB at most, {} MB more than before at the end",
        in_mb(before),
        in_mb(most),
        in_mb(left)
    );
    assert!(left <= LEFT, "{} MB are not given back", in_mb(left));
    assert!(matches!(
        thumbnails.get(&models[0]),
        Some(Thumbnail::Picture(_))
    ));
}
