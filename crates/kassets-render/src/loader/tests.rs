//! No time decides of a result: the reader stops at each model until the test lets it go. The
//! delays are only there for a test that fails to end.

mod again;
mod large;

use std::collections::HashMap;
use std::fs::File;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

use kassets_core::limits::{ModelLimits, has};
use kassets_core::{Finding, FindingKind, Model};
use tempfile::TempDir;

use super::*;
use crate::{COLOR_FORMAT, Camera, Driver, Gpu, Light, Renderer, Request, View};

const TOO_LONG: Duration = Duration::from_secs(60);
const LARGE: u64 = 1 << 40;

#[derive(Clone, Copy)]
enum End {
    /// With this many bytes, about.
    Give(usize),
    Fail,
    Panic,
    /// Stops there if the model is no longer wanted.
    GiveUp,
}

/// What each model has to do, once the test has said it.
#[derive(Default)]
struct Gates {
    ends: Mutex<HashMap<String, End>>,
    /// What the next readings say the model is made of.
    made_of: Mutex<Sources>,
    opened: Condvar,
}

impl Gates {
    fn open(&self, name: &str, end: End) {
        self.ends.lock().unwrap().insert(name.to_owned(), end);
        self.opened.notify_all();
    }

    fn pass(&self, name: &str) -> End {
        let ends = self.ends.lock().unwrap();
        let shut = |ends: &mut HashMap<String, End>| !ends.contains_key(name);
        let waited = self.opened.wait_timeout_while(ends, TOO_LONG, shut);
        waited.unwrap().0[name]
    }
}

struct Bench {
    loader: Loader,
    gates: Arc<Gates>,
    /// The names of the models whose reading begins.
    begun: Receiver<String>,
    woken: Receiver<()>,
    folder: Folder,
    home: TempDir,
}

impl Bench {
    fn new(memory: u64) -> Self {
        let home = tempfile::tempdir().unwrap();
        let folder = Folder::open(home.path()).unwrap();
        let gates = Arc::new(Gates::default());
        let (begin, begun) = mpsc::channel();
        let (wake, woken) = mpsc::channel();
        let wake = move || {
            let _ = wake.send(());
        };
        let doors = gates.clone();
        let read = move |folder: &Folder,
                         path: &Path,
                         sources: &mut Sources,
                         still_wanted: &dyn Fn() -> bool| {
            let name = name(path);
            *sources = doors.made_of.lock().unwrap().clone();
            begin.send(name.clone()).unwrap();
            match doors.pass(&name) {
                End::Give(bytes) => Some(Ok(ready(folder, &name, bytes))),
                End::Fail => Some(Err(ReadError {
                    file: path.to_owned(),
                    kind: ReadErrorKind::Damaged,
                    place: String::new(),
                    what: "it is cut".to_owned(),
                })),
                End::Panic => panic!("no luck with\n{name}"),
                End::GiveUp => still_wanted().then(|| Ok(ready(folder, &name, 0))),
            }
        };
        Self {
            loader: Loader::with_reader(memory, wake, read).unwrap(),
            gates,
            begun,
            woken,
            folder,
            home,
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.home.path().join(name)
    }

    /// Asks for a model, whose file is made if there is none.
    fn ask(&self, name: &str) {
        let path = self.path(name);
        if !path.exists() {
            fs::write(&path, name).unwrap();
        }
        self.loader.ask(&self.folder, &path, &With::default());
    }

    /// Asks for a model and waits until its reading begins.
    fn begin(&self, name: &str) {
        self.ask(name);
        assert_eq!(self.next_begun(), name);
    }

    fn next_begun(&self) -> String {
        self.begun.recv_timeout(TOO_LONG).expect("nothing is read")
    }

    fn nothing_begun(&self) -> bool {
        self.begun.try_recv() == Err(TryRecvError::Empty)
    }

    fn answer(&self) -> Result<Loaded, ReadError> {
        loop {
            let woken = self.woken.recv_timeout(TOO_LONG);
            woken.expect("no answer comes");
            // It may have been called for an answer that is no longer there.
            if let Some(answer) = self.loader.take() {
                return answer.map_err(of_file);
            }
        }
    }

    /// The name of the model that is given.
    fn given(&self) -> String {
        let loaded = self.answer().unwrap_or_else(|error| panic!("{error}"));
        loaded.facts.findings[0].place.clone()
    }

    fn error(&self) -> ReadError {
        self.answer().err().expect("a model is given")
    }

    /// Asks for a model that nothing holds. Whether it was read, and not only found in memory.
    fn is_read(&self, name: &str, bytes: usize) -> bool {
        self.gates.open(name, End::Give(bytes));
        self.ask(name);
        assert_eq!(self.given(), name);
        match self.begun.try_recv() {
            Ok(begun) => {
                assert_eq!(begun, name);
                true
            }
            Err(_) => false,
        }
    }

    /// Reads a model until what it is made of is known well: a file that changed just before a
    /// reading may have changed just after.
    fn read_until_known(&self, name: &str) {
        let start = Instant::now();
        while self.is_read(name, 0) {
            assert!(start.elapsed() < TOO_LONG, "it is read each time");
        }
    }

    /// Asks after a change. Whether the model was read, whatever that gave.
    fn is_read_again(&self, folder: &Folder, name: &str) -> bool {
        self.loader
            .ask_again(folder, &self.path(name), &With::default());
        let _ = self.answer();
        self.begun.try_recv().is_ok()
    }

    /// Waits until this many readings are left.
    fn until_running(&self, count: usize) {
        let start = Instant::now();
        while self.loader.shared.lock().running.len() != count {
            assert!(start.elapsed() < TOO_LONG, "a reading does not end");
            thread::yield_now();
        }
    }
}

fn of_file(error: Unread) -> ReadError {
    match error {
        Unread::File(error) => error,
        other => panic!("{other}"),
    }
}

fn name(path: &Path) -> String {
    path.file_name().unwrap().to_string_lossy().into_owned()
}

/// A model that shows nothing and says its name.
fn ready(folder: &Folder, name: &str, bytes: usize) -> Ready {
    let mut prepared = Prepared::new(folder, &Model::default(), &Limits::default());
    prepared.pictures = vec![Arc::new(Packed::made(Pixels {
        levels: vec![vec![0; bytes]],
        ..Pixels::flat([0; 4])
    }))];
    let finding = Finding::new(FindingKind::NothingShown, name, "");
    let facts = Facts {
        size_m: None,
        triangles: 0,
        unique_triangles: 0,
        meshes: 0,
        parts: Vec::new(),
        sources: None,
        matters: Vec::new(),
        materials: Vec::new(),
        textures: Vec::new(),
        findings: vec![finding],
    };
    Ready {
        prepared,
        facts: Arc::new(facts),
        measures: Arc::default(),
        places: Arc::new(Places::of(&Model::default())),
        correction: None,
        script: Scripted::default(),
        model: Arc::default(),
        spent: Default::default(),
        gaps_wait: false,
        judging: None,
        laid_out: None,
    }
}

#[test]
fn only_the_last_model_asked_for_is_given() {
    let bench = Bench::new(LARGE);
    for name in ["0", "1", "2"] {
        bench.begin(name);
    }
    for index in 3..10 {
        bench.ask(&index.to_string());
    }
    // Every reader is held: those between are never begun.
    bench.gates.open("2", End::Give(0));
    assert_eq!(bench.next_begun(), "9");
    bench.gates.open("0", End::Give(0));
    bench.until_running(2);
    assert!(bench.loader.take().is_none());
    bench.gates.open("9", End::Give(0));
    assert_eq!(bench.given(), "9");
    bench.gates.open("1", End::Give(0));
    bench.until_running(0);
    assert!(bench.loader.take().is_none());
    assert!(bench.nothing_begun());

    // An answer that nobody took is not the one of what is asked for next.
    bench.gates.open("a", End::Give(0));
    bench.ask("a");
    bench.woken.recv_timeout(TOO_LONG).unwrap();
    bench.ask("b");
    assert!(bench.loader.take().is_none());
    bench.gates.open("b", End::Give(0));
    assert_eq!(bench.given(), "b");
}

#[test]
fn a_slow_model_does_not_hold_the_next_one() {
    let bench = Bench::new(LARGE);
    bench.begin("slow");
    assert!(bench.is_read("next", 0));

    // A model already seen comes back even when every reader is held.
    bench.begin("slow 2");
    bench.begin("slow 3");
    assert!(!bench.is_read("next", 0));
    for name in ["slow", "slow 2", "slow 3"] {
        bench.gates.open(name, End::Give(0));
    }
}

#[test]
fn a_model_beside_another_takes_nothing_of_it() {
    let bench = Bench::new(LARGE);
    let beside = bench.loader.beside().unwrap();
    bench.begin("shown.glb");
    let guest = bench.path("guest.glb");
    fs::write(&guest, "guest").unwrap();
    beside.ask(&bench.folder, &guest, &With::default());
    assert_eq!(bench.next_begun(), "guest.glb");
    bench.gates.open("guest.glb", End::Give(1));
    bench.woken.recv_timeout(TOO_LONG).unwrap();
    // The one that is looked at is still awaited, and is not given up.
    assert!(bench.loader.take().is_none() && bench.loader.is_awaited());
    assert!(matches!(beside.take(), Some(Ok(_))));
    bench.gates.open("shown.glb", End::Give(1));
    assert_eq!(bench.given(), "shown.glb");
    assert!(beside.take().is_none());
}

#[test]
fn a_model_that_fails_or_panics_gives_an_error() {
    let bench = Bench::new(LARGE);
    bench.gates.open("cut", End::Fail);
    bench.ask("cut");
    assert_eq!(bench.error().what, "it is cut");

    // More of them than there are readers.
    for index in 0..=READERS {
        let name = format!("bad {index}");
        bench.gates.open(&name, End::Panic);
        bench.ask(&name);
        let error = bench.error();
        assert_eq!(error.file, bench.path(&name));
        let what = format!("Kassets failed while reading it: no luck with {name}");
        assert_eq!(error.what, what);
    }
    while bench.begun.try_recv().is_ok() {}
    assert!(bench.is_read("next", 0));
}

#[test]
fn a_model_seen_again_is_not_read_again() {
    let bench = Bench::new(LARGE);
    assert!(bench.is_read("chair", 0));
    assert!(bench.is_read("table", 0));
    assert!(!bench.is_read("chair", 0));

    // By another path to the same file.
    std::os::unix::fs::symlink(bench.path("chair"), bench.path("link")).unwrap();
    bench.ask("link");
    assert_eq!(bench.given(), "chair");
    assert!(bench.nothing_begun());

    // Another size, then another date.
    fs::write(bench.path("chair"), "another chair").unwrap();
    assert!(bench.is_read("chair", 0));
    assert!(!bench.is_read("chair", 0));
    let file = File::options().write(true).open(bench.path("chair"));
    file.unwrap().set_modified(SystemTime::UNIX_EPOCH).unwrap();
    assert!(bench.is_read("chair", 0));

    // The same file, where textures are looked for in another folder.
    fs::create_dir(bench.path("inside")).unwrap();
    let inside = bench.path("inside").join("lamp");
    fs::write(&inside, "lamp").unwrap();
    bench.gates.open("lamp", End::Give(0));
    for folder in [
        bench.folder.clone(),
        Folder::open(&bench.path("inside")).unwrap(),
    ] {
        bench.loader.ask(&folder, &inside, &With::default());
        assert_eq!(bench.given(), "lamp");
        assert_eq!(bench.next_begun(), "lamp");
    }
}

#[test]
fn a_model_is_read_again_when_a_file_it_was_read_from_changes() {
    let bench = Bench::new(LARGE);
    let root = bench.folder.root().to_owned();
    let picture = root.join("wood.png");
    fs::write(&picture, "wood").unwrap();
    *bench.gates.made_of.lock().unwrap() = Sources {
        files: vec![picture.clone()],
        missing: vec!["chair.bin".to_owned()],
        names: vec!["seat".to_owned()],
        ..Sources::default()
    };
    bench.read_until_known("chair");
    assert!(!bench.is_read_again(&bench.folder, "chair"));

    // Saved again, gone, and back.
    fs::write(&picture, "another wood").unwrap();
    assert!(bench.is_read("chair", 0));
    bench.read_until_known("chair");
    fs::remove_file(&picture).unwrap();
    assert!(bench.is_read_again(&bench.folder, "chair"));
    assert!(!bench.is_read_again(&bench.folder, "chair"));
    fs::write(&picture, "wood").unwrap();
    assert!(bench.is_read_again(&bench.folder, "chair"));
    bench.read_until_known("chair");

    // A file of another model.
    fs::write(root.join("lamp.png"), "lamp").unwrap();
    assert!(!bench.is_read_again(&bench.folder.listed_again(), "chair"));
    // A picture that one of its names was looked for by, once the folder is listed again.
    fs::write(root.join("seat.png"), "seat").unwrap();
    assert!(!bench.is_read_again(&bench.folder, "chair"));
    let folder = bench.folder.listed_again();
    assert!(bench.is_read_again(&folder, "chair"));
    assert!(!bench.is_read_again(&folder, "chair"));
    // Geometry that was not there.
    fs::write(root.join("chair.bin"), "corners").unwrap();
    assert!(bench.is_read_again(&folder, "chair"));
}

#[test]
fn a_model_that_fails_is_only_read_again_once_it_changes() {
    let bench = Bench::new(LARGE);
    bench.gates.open("cut", End::Fail);
    bench.ask("cut");
    assert_eq!(bench.error().what, "it is cut");
    assert_eq!(bench.next_begun(), "cut");

    bench
        .loader
        .ask_again(&bench.folder, &bench.path("cut"), &With::default());
    assert_eq!(bench.error().what, "it is cut");
    assert!(bench.nothing_begun());
    // Whoever asks for it by hand has a reason to.
    bench.ask("cut");
    assert_eq!(bench.error().what, "it is cut");
    assert_eq!(bench.next_begun(), "cut");

    fs::write(bench.path("cut"), "whole again").unwrap();
    bench.gates.open("cut", End::Give(0));
    bench
        .loader
        .ask_again(&bench.folder, &bench.path("cut"), &With::default());
    assert_eq!(bench.given(), "cut");
}

#[test]
fn a_reading_begun_before_a_change_is_not_waited_for() {
    let bench = Bench::new(LARGE);
    bench.begin("chair");
    // A texture changed: the model itself is the same file.
    bench
        .loader
        .ask_again(&bench.folder, &bench.path("chair"), &With::default());
    assert_eq!(bench.next_begun(), "chair");
    bench.gates.open("chair", End::Give(0));
    assert_eq!(bench.given(), "chair");
}

#[test]
fn a_model_asked_for_again_while_it_is_read_is_not_begun_twice() {
    let bench = Bench::new(LARGE);
    bench.begin("chair");
    bench.begin("table");
    bench.ask("chair");
    // It stops half way only if it is no longer wanted.
    bench.gates.open("chair", End::GiveUp);
    assert_eq!(bench.given(), "chair");
    assert!(bench.nothing_begun());

    // One that is no longer wanted stops, and is read again when it is asked for.
    bench.begin("lamp");
    bench.begin("bench");
    bench.gates.open("lamp", End::GiveUp);
    bench.until_running(2);
    assert!(bench.is_read("lamp", 0));

    // One that went to its end is not lost.
    bench.gates.open("table", End::Give(0));
    bench.gates.open("bench", End::Give(0));
    bench.until_running(0);
    assert!(!bench.is_read("table", 0));
}

#[test]
fn the_memory_of_the_models_seen_is_bounded() {
    // Two of them and a half.
    let bench = Bench::new(2_500_000);
    assert!(bench.is_read("a", 1_000_000));
    assert!(bench.is_read("b", 1_000_000));
    assert!(!bench.is_read("a", 1_000_000));
    // The oldest seen is now `b`.
    assert!(bench.is_read("c", 1_000_000));
    assert!(!bench.is_read("a", 1_000_000));
    assert!(!bench.is_read("c", 1_000_000));
    assert!(bench.is_read("b", 1_000_000));

    // One larger than all that is given, and takes the place of nothing.
    assert!(bench.is_read("huge", 3_000_000));
    assert!(!bench.is_read("c", 1_000_000));
    assert!(!bench.is_read("b", 1_000_000));
    assert!(bench.is_read("huge", 3_000_000));

    // One that was read for nothing takes the place of nothing that was seen.
    bench.begin("unseen");
    bench.begin("d");
    bench.gates.open("unseen", End::Give(1_000_000));
    bench.until_running(1);
    bench.gates.open("d", End::Give(0));
    assert_eq!(bench.given(), "d");
    assert!(!bench.is_read("c", 1_000_000));
    assert!(!bench.is_read("b", 1_000_000));
    assert!(bench.is_read("unseen", 1_000_000));
}

#[test]
fn what_is_laid_out_is_counted_in_the_memory() {
    // Two of them and a half, of models that hold nothing.
    let bench = Bench::new(2_500_000);
    let lay_out = |_: &Ready, _: &Path| LaidOut {
        what: Arc::new(()),
        bytes: 1_000_000,
    };
    bench.loader.lay_out_with(Arc::new(lay_out));
    for name in ["a", "b", "c"] {
        assert!(bench.is_read(name, 0));
    }
    assert!(!bench.is_read("c", 0));
    assert!(!bench.is_read("b", 0));
    assert!(bench.is_read("a", 0), "all three are kept");
}

#[test]
fn a_model_too_large_to_be_kept_is_not_read_again_while_it_is_shown() {
    let bench = Bench::new(0);
    bench.gates.open("huge", End::Give(1_000_000));
    bench.ask("huge");
    let shown = bench.answer().expect("it is given");
    assert_eq!(bench.next_begun(), "huge");
    bench.ask("huge");
    let again = bench.answer().expect("it is given");
    assert_eq!(shown.prepared.id, again.prepared.id);
    assert!(bench.nothing_begun());

    drop((shown, again));
    assert!(bench.is_read("huge", 1_000_000));
}

#[test]
fn asking_never_waits() {
    let bench = Bench::new(LARGE);
    for name in ["0", "1", "2"] {
        bench.begin(name);
    }
    // The readers are let go only once all this is over: if it waited, it would never end.
    for index in 3..1_000 {
        bench.ask(&index.to_string());
        assert!(bench.loader.take().is_none());
    }
    let Bench { loader, gates, .. } = bench;
    drop(loader);
    for name in ["0", "1", "2"] {
        gates.open(name, End::Give(0));
    }
}

#[test]
fn a_model_that_nobody_holds_is_freed_by_another_thread() {
    let home = tempfile::tempdir().unwrap();
    let folder = Folder::open(home.path()).unwrap();
    let (freed, to_free) = mpsc::channel();
    let (model, sources) = (Stamp::of(home.path()), Sources::default());
    let made_of = MadeOf {
        files: Files::new(&folder, home.path(), model, sources, SystemTime::now()),
        names: Vec::new(),
        folder: folder.clone(),
    };
    let from = Key::of(&Ask {
        folder: folder.clone(),
        path: home.path().to_owned(),
        with: With::default(),
        is_again: false,
    });
    let loaded = Loaded(Arc::new(Held {
        ready: Some((ready(&folder, "chair", 0), made_of)),
        memory: 0,
        from: (from, home.path().to_owned()),
        notes: None,
        freed,
    }));
    let other = loaded.clone();
    drop(loaded);
    assert!(matches!(to_free.try_recv(), Err(TryRecvError::Empty)));
    drop(other);
    assert_eq!(to_free.recv().unwrap().0.facts.findings[0].place, "chair");
}

#[test]
fn a_real_model_is_read_and_measured() {
    let demo = Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../assets/demo");
    let folder = Folder::open(&demo).unwrap();
    let (wake, woken) = mpsc::channel();
    let wake = move || {
        let _ = wake.send(());
    };
    let loader = Loader::new(Limits::default(), LARGE, wake).unwrap();

    loader.ask(&folder, &demo.join("chair.glb"), &With::default());
    woken.recv_timeout(TOO_LONG).unwrap();
    let chair = loader.take().unwrap().unwrap_or_else(|e| panic!("{e}"));
    assert!(chair.facts.triangles > 0);
    let prepared = &chair.prepared;
    let vertices: usize = prepared.shapes.iter().map(|s| s.vertices.len()).sum();
    let vertices = vertices * size_of::<[f32; crate::prepared::VERTEX_FLOATS]>();
    let least = vertices as u64 + prepared.decoded();
    // The triangles, and the room that lists keep to grow.
    let memory = prepared.memory();
    assert!(least < memory && memory < 3 * least, "{memory} for {least}");

    let gone = demo.join("gone.glb");
    loader.ask(&folder, &gone, &With::default());
    woken.recv_timeout(TOO_LONG).unwrap();
    let error = of_file(loader.take().unwrap().err().unwrap());
    assert_eq!(error.file, gone);
    assert_eq!(error.what, "the file is not found");
}

#[test]
fn a_model_is_read_again_when_its_correction_changes() {
    let home = tempfile::tempdir().unwrap();
    let demo = Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../assets/demo");
    let model = home.path().join("chair.glb");
    fs::copy(demo.join("chair_simple.glb"), &model).unwrap();
    let folder = Folder::open(home.path()).unwrap();
    let (wake, woken) = mpsc::channel();
    let wake = move || {
        let _ = wake.send(());
    };
    let loader = Loader::new(Limits::default(), LARGE, wake).unwrap();
    let read = || {
        loader.ask_again(&folder, &model, &With::default());
        woken.recv_timeout(TOO_LONG).unwrap();
        loader.take().unwrap().unwrap_or_else(|e| panic!("{e}"))
    };
    let height = |loaded: &Loaded| loaded.facts.size_m.unwrap().height;
    let kept = |text: &str| fs::write(home.path().join("kassets.toml"), text).unwrap();

    let as_said = read();
    kept("[scale]\n\"./\" = 2\n");
    let corrected = read();
    assert!((height(&corrected) / height(&as_said) - 2.0).abs() < 1e-3);
    let size = corrected.prepared.bounds.unwrap().size().y;
    assert!((f64::from(size) - height(&corrected)).abs() < 1e-5);
    // Another change of the file is none of the model.
    kept("[categories]\n\"./\" = \"Seats\"\n\n[scale]\n\"./\" = 2\n");
    assert!(Arc::ptr_eq(&read().0, &corrected.0));

    // Nor are limits that are not understood: they take no size.
    kept("[limits]\ntriangle = 3\n\n[scale]\n\"./\" = 2\n");
    assert!(Arc::ptr_eq(&read().0, &corrected.0));

    // Damaged, the model is still there, and it is said.
    kept("[scale]\n\"./\" = 0\n");
    let damaged = read();
    assert_eq!(height(&damaged), height(&as_said));
    let judging = damaged.judging.as_ref().expect("its picture comes first");
    let (facts, _) = judging.judge(&|| true).expect("it is wanted");
    let mut findings = facts.findings.iter();
    assert!(findings.any(|finding| finding.kind == FindingKind::NotCorrected));
}

/// A square of a metre whose colour is a picture beside it.
const STOOL: &str = r#"{
    "asset": { "version": "2.0" },
    "nodes": [{ "name": "stool", "mesh": 0 }],
    "meshes": [{ "primitives": [{
        "attributes": { "POSITION": 0, "TEXCOORD_0": 1 }, "indices": 2, "material": 0
    }] }],
    "materials": [{ "name": "wood", "pbrMetallicRoughness": { "baseColorTexture": { "index": 0 } } }],
    "textures": [{ "source": 0 }],
    "images": [{ "uri": "wood.png" }],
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
    "buffers": [{ "byteLength": 104, "uri": "stool.bin" }]
}"#;

/// The corners of the square, their coordinates and its triangles.
fn square() -> Vec<u8> {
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
    bytes
}

/// The model read by a loader, with a picture of this side.
fn stool(home: &Path, side: u32) -> Loaded {
    let pixel = |x: u32, y: u32| image::Rgb([(x % 256) as u8, (y % 256) as u8, 60]);
    let picture = image::RgbImage::from_fn(side, side, pixel);
    picture.save(home.join("wood.png")).unwrap();
    fs::write(home.join("stool.bin"), square()).unwrap();
    fs::write(home.join("stool.gltf"), STOOL).unwrap();
    let folder = Folder::open(home).unwrap();
    let (wake, woken) = mpsc::channel();
    let wake = move || {
        let _ = wake.send(());
    };
    let loader = Loader::new(Limits::default(), LARGE, wake).unwrap();
    let path = folder.root().join("stool.gltf");
    loader.ask(&folder, &path, &With::default());
    woken.recv_timeout(TOO_LONG).unwrap();
    let stool = loader.take().unwrap().unwrap_or_else(|e| panic!("{e}"));
    assert!(stool.prepared.findings.is_empty());
    stool
}

#[test]
fn the_textures_of_a_model_are_not_kept_twice() {
    let home = tempfile::tempdir().unwrap();
    let stool = stool(home.path(), 1024);
    // Four bytes a pixel, from 1024 on a side to one.
    let decoded: u64 = (0..=10).map(|level| 4_u64 << (2 * level)).sum();
    let before = stool.prepared.memory();
    assert!(before > decoded, "{before} bytes for {decoded} of pixels");

    let gpu = Gpu::open(Driver::Software).expect("the tests need lavapipe");
    let renderer = Renderer::new(&gpu.device, &gpu.queue, COLOR_FORMAT).unwrap();
    let uploader = renderer.uploader();
    let scene = uploader.upload(&stool.prepared, Light::default(), &|| true);
    let scene = scene.expect("it is wanted").unwrap();
    let let_go = before - stool.prepared.memory();
    let kept = decoded - let_go;
    assert_eq!(kept, 0, "bytes of pixels are held here and on the card");
    assert!(scene.memory > decoded);
    assert_eq!(stool.prepared.decoded(), usual());
}

/// The bytes of the pictures that every model has.
fn usual() -> u64 {
    let home = tempfile::tempdir().unwrap();
    let folder = Folder::open(home.path()).unwrap();
    Prepared::new(&folder, &Model::default(), &Limits::default()).decoded()
}

#[test]
fn a_model_comes_back_on_another_device_without_its_files() {
    let home = tempfile::tempdir().unwrap();
    let stool = stool(home.path(), 256);
    let bounds = stool.prepared.bounds.unwrap();
    let request = Request::new(Camera::named(View::Front, &bounds, 1.0), 64, 64);
    let draw = || {
        let gpu = Gpu::open(Driver::Software).expect("the tests need lavapipe");
        let mut renderer = Renderer::new(&gpu.device, &gpu.queue, COLOR_FORMAT).unwrap();
        let uploader = renderer.uploader();
        let scene = uploader.upload(&stool.prepared, request.light, &|| true);
        let scene = scene.expect("it is wanted").unwrap();
        assert_eq!(stool.prepared.decoded(), usual());
        renderer.picture(&scene, &request).unwrap()
    };
    assert!(stool.prepared.decoded() > usual());
    let before = draw();
    drop(home);
    assert!(draw() == before, "the picture is not the same");
}

#[test]
fn only_the_last_model_given_holds_its_pixels() {
    let demo = Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../assets/demo");
    let folder = Folder::open(&demo).unwrap();
    let (wake, woken) = mpsc::channel();
    let wake = move || {
        let _ = wake.send(());
    };
    let loader = Loader::new(Limits::default(), LARGE, wake).unwrap();
    let read = |name: &str| {
        loader.ask(&folder, &demo.join(name), &With::default());
        woken.recv_timeout(TOO_LONG).unwrap();
        loader.take().unwrap().unwrap_or_else(|e| panic!("{e}"))
    };
    let first = read("chair.glb");
    assert!(first.prepared.decoded() > usual());
    // The first one has not been on a card, and will be decoded again if it is asked for.
    let second = read("chair_simple.glb");
    assert_eq!(first.prepared.decoded(), usual());
    assert!(second.prepared.decoded() > usual());
    assert_eq!(read("chair.glb").prepared.id, first.prepared.id);
}

#[test]
fn a_model_is_read_again_when_what_is_left_out_changes() {
    let home = tempfile::tempdir().unwrap();
    let demo = Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../assets/demo");
    let model = home.path().join("chair.glb");
    fs::copy(demo.join("chair_simple.glb"), &model).unwrap();
    let folder = Folder::open(home.path()).unwrap();
    let (wake, woken) = mpsc::channel();
    let wake = move || {
        let _ = wake.send(());
    };
    let loader = Loader::new(Limits::default(), LARGE, wake).unwrap();
    let read = || {
        loader.ask_again(&folder, &model, &With::default());
        woken.recv_timeout(TOO_LONG).unwrap();
        loader.take().unwrap().unwrap_or_else(|e| panic!("{e}"))
    };
    let kept = |text: &str| fs::write(home.path().join("kassets.toml"), text).unwrap();

    kept("[checks]\nleave_out = [\"Labels\"]\n");
    let first = read();
    kept("[categories]\n\"./\" = \"Seats\"\n\n[checks]\nleave_out = [\"Labels\"]\n");
    assert!(Arc::ptr_eq(&read().0, &first.0));
    // Its findings may be others.
    kept("[checks]\nleave_out = [\"Labels\", \"wood\"]\n");
    assert!(!Arc::ptr_eq(&read().0, &first.0));
}

#[test]
fn a_model_is_measured_apart_once_its_project_asks() {
    let home = tempfile::tempdir().unwrap();
    let demo = Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../assets/demo");
    let model = home.path().join("chair.glb");
    fs::copy(demo.join("chair_simple.glb"), &model).unwrap();
    let folder = Folder::open(home.path()).unwrap();
    let (wake, woken) = mpsc::channel();
    let wake = move || {
        let _ = wake.send(());
    };
    let loader = Loader::new(Limits::default(), LARGE, wake).unwrap();
    let read = || {
        loader.ask_again(&folder, &model, &With::default());
        woken.recv_timeout(TOO_LONG).unwrap();
        loader.take().unwrap().unwrap_or_else(|e| panic!("{e}"))
    };
    let kept = |text: &str| fs::write(home.path().join("kassets.toml"), text).unwrap();
    let own = ModelLimits::default();

    kept("[limits]\nparts = 100\n");
    let has_apart = |loaded: &Loaded| {
        let judging = loaded.judging.as_ref().expect("its picture comes first");
        let (facts, measures) = judging.judge(&|| true).expect("it is wanted");
        has(&own, &facts, &measures).contains_key(&Kind::Apart)
    };
    let first = read();
    assert!(!has_apart(&first));
    // A line for a category is enough: the category of the model is not asked.
    kept("[limits.categories.\"Lamps\"]\napart = 0.002\n");
    let second = read();
    assert!(!Arc::ptr_eq(&second.0, &first.0));
    assert!(has_apart(&second));
}

#[test]
fn a_check_that_fails_is_told_and_ends_no_thread() {
    let home = tempfile::tempdir().unwrap();
    let stool = stool(home.path(), 8);
    let fails = |_: &dyn Fn() -> bool| -> Option<(Facts, Measures)> { panic!("a corner too far") };
    let judging = Judging {
        judged: OnceLock::new(),
        judge: Box::new(fails),
        parts: None,
        counted: stool.facts.clone(),
        path: PathBuf::from("stool.gltf"),
    };
    let (facts, _) = judging.judge(&|| true).expect("it is told");
    let [finding] = facts.findings.as_slice() else {
        panic!("{:?}", facts.findings)
    };
    assert!(finding.what.contains("a corner too far"), "{finding:?}");
    // What was counted stays, and it is not tried again.
    assert_eq!(facts.size_m, stool.facts.size_m);
    let (again, _) = judging.judge(&|| true).expect("it is told");
    assert!(Arc::ptr_eq(&again, &facts));
}
