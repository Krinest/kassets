//! Large models, read for real: what they take is counted to the byte, and their time is held loosely.

use std::cell::Cell;

use kassets_core::read_model;

use super::*;
use crate::lighting::{self, Shadows, TRIANGLES_AN_IMAGE};
use crate::prepared::{PLACE_FLOATS, VERTEX_FLOATS};
use crate::sending::{STEP, Stop};
use crate::wearing::Change;
use crate::{COLOR_FORMAT, Driver, Gpu, Renderer, Scene};

#[path = "../../../../kassets-core/tests/large/mod.rs"]
mod models;

/// What the window lets the models that were seen take in memory, then on the card.
const IN_MEMORY: u64 = 1 << 30;
const ON_CARD: u64 = 512 << 20;

/// The bytes of a [sheet](models::sheet), as it is drawn.
fn bytes((across, along): (u32, u32)) -> u64 {
    let vertices = u64::from(across + 1) * u64::from(along + 1);
    let triangles = 2 * u64::from(across) * u64::from(along);
    vertices * (VERTEX_FLOATS * 4) as u64 + triangles * 12
}

/// The bytes of a [sheet](models::sheet) as its file has it, which its zones are put on: of each vertex,
/// where it is, its normal and its coordinates.
fn as_read((across, along): (u32, u32)) -> u64 {
    let vertices = u64::from(across + 1) * u64::from(along + 1);
    let triangles = 2 * u64::from(across) * u64::from(along);
    vertices * (12 + 12 + 8) + triangles * 12
}

struct Reader {
    loader: Loader,
    woken: Receiver<()>,
    folder: Folder,
}

impl Reader {
    fn new(folder: &Folder, limits: Limits, memory: u64) -> Self {
        let (wake, woken) = mpsc::channel();
        let wake = move || {
            let _ = wake.send(());
        };
        Self {
            loader: Loader::new(limits, memory, wake).unwrap(),
            woken,
            folder: folder.clone(),
        }
    }

    fn give(&self, name: &str) -> Loaded {
        let path = self.folder.root().join(name);
        self.loader.ask(&self.folder, &path, &With::default());
        let woken = self.woken.recv_timeout(models::FIVE_MILLION_READ);
        woken.expect("no answer comes");
        let answer = self.loader.take().expect("it is the only one asked for");
        answer.unwrap_or_else(|error| panic!("{}", of_file(error)))
    }

    /// How many times a file was read.
    fn begun(&self) -> u64 {
        self.loader.shared.lock().begun
    }
}

/// About a gigabyte and a half, and half a minute.
#[test]
fn a_model_of_five_million_triangles_holds_in_its_memory() {
    let home = tempfile::tempdir().unwrap();
    models::write(
        &models::sheet(models::FIVE_MILLION),
        &home.path().join("sheet.glb"),
    );
    let folder = Folder::open(home.path()).unwrap();

    // Of each triangle, its corners as the file has them, then together.
    let needed = as_read(models::FIVE_MILLION) + 5_000_000 * 12;
    let limits = |memory| Limits {
        memory,
        ..Limits::default()
    };
    let path = folder.root().join("sheet.glb");
    let refused = read_model(&folder, &path, &limits(needed - 1));
    assert_eq!(refused.unwrap_err().kind, ReadErrorKind::TooLarge);

    let reader = Reader::new(&folder, limits(needed), IN_MEMORY);
    let start = Instant::now();
    let loaded = reader.give("sheet.glb");
    let took = start.elapsed();
    assert_eq!(loaded.facts.triangles, 5_000_000);
    assert_eq!(reader.begun(), 1);
    let geometry = bytes(models::FIVE_MILLION);
    let shapes = loaded.prepared.shapes.iter();
    assert_eq!(shapes.map(|shape| shape.bytes()).sum::<u64>(), geometry);
    // Its lists may have room left, up to as much again. It is kept, to come back at once.
    let held = loaded.0.memory - as_read(models::FIVE_MILLION);
    assert!((geometry..2 * geometry).contains(&held), "{held} bytes");
    assert_eq!(reader.loader.shared.lock().seen.len(), 1);

    let gpu = Gpu::open(Driver::Software).expect("the tests need lavapipe");
    let renderer = Renderer::new(&gpu.device, &gpu.queue, COLOR_FORMAT).unwrap();
    let steps = Cell::new(0);
    let still_wanted = || {
        steps.set(steps.get() + 1);
        true
    };
    // Not lit: without a card, 192 maps of so many triangles take far longer than all the rest.
    let scene = Scene::new(
        &renderer.common,
        &loaded.prepared,
        Shadows::EXACT.maps,
        &still_wanted,
    );
    let scene = match scene {
        Ok(scene) => scene,
        Err(Stop::Failed(error)) => panic!("{error}"),
        Err(Stop::NotWanted) => panic!("it is given up"),
    };
    assert!(scene.findings.is_empty(), "{:?}", scene.findings);
    let buffers = scene.shapes.iter().flatten();
    let buffers = buffers.map(|shape| shape.memory);
    assert_eq!(buffers.sum::<u64>(), geometry);
    // As many again for what does not move: they are too much for one image.
    let few = lighting::few(5_000_000, 1, TRIANGLES_AN_IMAGE);
    let usual: u64 = scene.pictures.iter().map(|picture| picture.memory).sum();
    // Its place, its number among those whose shadows are drawn, then among those in sight, its change,
    // where its shape starts, its draw; and what stands for the corners of pieces of a model that has none.
    let piece = (PLACE_FLOATS * 4 + 4 + 4 + size_of::<Change>() + 8 + 20) as u64;
    let expected = geometry
        + lighting::memory(Shadows::EXACT.maps, Shadows::EXACT.ground, few, few)
        + usual
        + piece
        + 16;
    assert_eq!(scene.memory, expected);
    assert!(scene.memory <= ON_CARD, "{} bytes", scene.memory);
    // The window never waits behind more than one of them.
    let least = geometry.div_ceil(STEP as u64);
    assert!(steps.get() >= least, "{} steps", steps.get());

    models::holds(
        "five million triangles are read",
        took,
        models::FIVE_MILLION_READ,
    );
}

#[test]
fn the_models_that_were_seen_are_let_go_beyond_the_limit() {
    const ALL: usize = 8;
    const KEPT: usize = 3;
    let size = (100, 100);
    let name = |at: usize| format!("sheet{at}.glb");
    let home = tempfile::tempdir().unwrap();
    for at in 0..ALL {
        // Each its own: those of the same shapes would share them, and count for one.
        let mut sheet = models::sheet(size);
        sheet.meshes[0].surfaces[0].positions[0].y = at as f32 / 1000.0;
        models::write(&sheet, &home.path().join(name(at)));
    }
    // Files are dated by a clock that is a little late: one that was just written may be read twice.
    thread::sleep(Duration::from_millis(50));
    let folder = Folder::open(home.path()).unwrap();

    // What a real one counts for is what it takes, or the limit would mean nothing.
    let one = Reader::new(&folder, Limits::default(), LARGE);
    let one = one.give(&name(0));
    let geometry = bytes(size);
    let lasting = one.0.memory - as_read(size);
    assert!(
        (geometry..2 * geometry).contains(&lasting),
        "{lasting} bytes"
    );
    // With the pixels of the usual pictures, which each model counts.
    let one = one.0.memory();

    // Three of them and a half.
    let limit = one * KEPT as u64 + one / 2;
    let reader = Reader::new(&folder, Limits::default(), limit);
    let mut given = Vec::new();
    for at in 0..ALL {
        given.push(Arc::downgrade(&reader.give(&name(at)).0));
        let state = reader.loader.shared.lock();
        let held: u64 = state.seen.iter().map(|(_, seen)| seen.0.memory()).sum();
        assert_eq!(state.seen.len(), (at + 1).min(KEPT));
        assert_eq!(held, one * state.seen.len() as u64);
        assert!(held <= limit, "{held} bytes");
    }
    // The others are given back, not only forgotten.
    let is_there: Vec<bool> = given.iter().map(|it| it.upgrade().is_some()).collect();
    let expected: Vec<bool> = (0..ALL).map(|at| at >= ALL - KEPT).collect();
    assert_eq!(is_there, expected);

    // Those that are kept come back without their file, which is read once more for the first one.
    assert_eq!(reader.begun(), ALL as u64);
    for at in ALL - KEPT..ALL {
        reader.give(&name(at));
    }
    assert_eq!(reader.begun(), ALL as u64);
    reader.give(&name(0));
    assert_eq!(reader.begun(), ALL as u64 + 1);
}
