//! No time decides of a result: the reader stops at each model until the test lets it go. The
//! delays are only there for a test that fails to end.

use std::collections::HashMap;
use std::fs::File;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

use kassets_core::{Finding, FindingKind, Model};
use tempfile::TempDir;

use super::*;
use crate::pixels::Pixels;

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
        let read = move |folder: &Folder, path: &Path, still_wanted: &dyn Fn() -> bool| {
            let name = name(path);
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
        self.loader.ask(&self.folder, &path);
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
                return answer;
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

    /// Waits until this many readings are left.
    fn until_running(&self, count: usize) {
        let start = Instant::now();
        while self.loader.shared.lock().running.len() != count {
            assert!(start.elapsed() < TOO_LONG, "a reading does not end");
            thread::yield_now();
        }
    }
}

fn name(path: &Path) -> String {
    path.file_name().unwrap().to_string_lossy().into_owned()
}

/// A model that shows nothing and says its name.
fn ready(folder: &Folder, name: &str, bytes: usize) -> Ready {
    let mut prepared = Prepared::new(folder, &Model::default(), &Limits::default());
    prepared.pictures = vec![Pixels {
        levels: vec![vec![0; bytes]],
        ..Pixels::flat([0; 4])
    }];
    let finding = Finding {
        kind: FindingKind::NothingShown,
        place: name.to_owned(),
        what: String::new(),
        count: 1,
    };
    let facts = Facts {
        size_m: None,
        triangles: 0,
        parts: Vec::new(),
        materials: Vec::new(),
        textures: Vec::new(),
        findings: vec![finding],
    };
    Ready { prepared, facts }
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
        bench.loader.ask(&folder, &inside);
        assert_eq!(bench.given(), "lamp");
        assert_eq!(bench.next_begun(), "lamp");
    }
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
fn a_model_too_large_to_be_kept_is_not_read_again_while_it_is_shown() {
    let bench = Bench::new(0);
    bench.gates.open("huge", End::Give(1_000_000));
    bench.ask("huge");
    let shown = bench.answer().ok().expect("it is given");
    assert_eq!(bench.next_begun(), "huge");
    bench.ask("huge");
    let again = bench.answer().ok().expect("it is given");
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
    let loaded = Loaded(Arc::new(Held {
        ready: Some(ready(&folder, "chair", 0)),
        memory: 0,
        freed,
    }));
    let other = loaded.clone();
    drop(loaded);
    assert!(matches!(to_free.try_recv(), Err(TryRecvError::Empty)));
    drop(other);
    assert_eq!(to_free.recv().unwrap().facts.findings[0].place, "chair");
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

    loader.ask(&folder, &demo.join("chair.glb"));
    woken.recv_timeout(TOO_LONG).unwrap();
    let chair = loader.take().unwrap().unwrap_or_else(|e| panic!("{e}"));
    assert!(chair.facts.triangles > 0);
    let prepared = &chair.prepared;
    let vertices: usize = prepared.shapes.iter().map(|s| s.vertices.len()).sum();
    let levels = prepared.pictures.iter().flat_map(|p| &p.levels);
    let pixels: usize = levels.map(Vec::len).sum();
    let least = (vertices * size_of::<[f32; crate::prepared::VERTEX_FLOATS]>() + pixels) as u64;
    // The triangles, and the room that lists keep to grow.
    let memory = prepared.memory();
    assert!(least < memory && memory < 3 * least, "{memory} for {least}");

    let gone = demo.join("gone.glb");
    loader.ask(&folder, &gone);
    woken.recv_timeout(TOO_LONG).unwrap();
    let error = loader.take().unwrap().err().unwrap();
    assert_eq!(error.file, gone);
    assert_eq!(error.what, "the file is not found");
}
