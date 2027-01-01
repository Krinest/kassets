//! Large models, on the disk and read for real: what the window builds of a folder of them, and what
//! its thread does while one is read. The scheduler of a test sends a model to the card in the thread
//! of the window: none of them is sent here.

use std::sync::atomic::{AtomicBool, Ordering};

use kassets_core::read_with_sources;

use super::grid::easel_with;
use super::scripts::{a_box as a_script, running_with};
use super::*;
use crate::window::pose::Act;

#[path = "../../../../../kassets-core/tests/large/mod.rs"]
mod models;

/// The name of the model the keys are on, once it is in the picture and nothing in sight awaits its own.
fn look(bench: &mut Bench) -> String {
    let chosen = bench.chosen().expect("a model is chosen");
    let name = chosen.file_stem().unwrap().to_string_lossy().into_owned();
    bench.wait(&name, |bench| bench.shown().as_ref() == Some(&name));
    bench.wait_for_pictures(&name, |bench| {
        bench.read(|library| !library.pictures.as_ref().unwrap().has_awaited())
    });
    name
}

/// The camera goes a little around the model, for the window to have an image to draw.
fn turn(bench: &mut Bench) {
    let turn = |library: &mut Library, cx: &mut Context<Library>| {
        let act = Act::Turn(12.0, 0.0);
        library.view.update(cx, |view, cx| view.act(act, cx));
    };
    bench.library.update(&mut bench.cx, turn);
    bench.cx.run_until_parked();
}

/// What is there, sorted, and whether each is there once.
fn sorted(mut names: Vec<String>) -> (Vec<String>, bool) {
    let count = names.len();
    names.sort();
    names.dedup();
    let is_once = names.len() == count;
    (names, is_once)
}

#[gpui_kit::test]
fn a_folder_of_five_thousand_models_builds_what_is_in_sight(cx: &mut TestAppContext) {
    // The models that are read for the picture of the window, in their order.
    let read = Arc::new(Mutex::new(Vec::new()));
    let (list, limits) = (read.clone(), Limits::default());
    let reader =
        move |folder: &Folder, path: &Path, sources: &mut Sources, _: &dyn Fn() -> bool| {
            let name = path.file_stem().unwrap().to_string_lossy().into_owned();
            list.lock().unwrap().push(name);
            let reading = read_with_sources(folder, path, &limits, sources);
            Some(reading.map(|reading| Ready {
                prepared: Prepared::new(folder, &reading.model, &limits),
                facts: Arc::new(Facts::of(path, &reading, folder).unwrap()),
                measures: Arc::default(),
                places: Arc::new(Places::of(&reading.model)),
                correction: None,
                script: Scripted::default(),
                model: Arc::new(reading.model),
                spent: Default::default(),
                gaps_wait: false,
                judging: None,
                laid_out: None,
            }))
        };
    let loader = Loader::with_reader(1 << 30, || {}, reader).unwrap();
    let (mut bench, easel) = easel_with(loader, None, cx);
    bench.calm(true);
    let folder = bench.home.path().join("opened");
    models::fill(&folder, models::FIVE_THOUSAND_MODELS);

    let start = Instant::now();
    bench.open(&folder);
    bench.wait("the first model", |bench| bench.shown().is_some());
    let took = start.elapsed();
    bench.settle();
    assert_eq!(bench.count(), "5,000");

    // The height of the window, and the row that is measured.
    let most = 600 / ROW as usize + 4;
    let once = |bench: &mut Bench| {
        let before = bench.read(|library| library.built);
        bench.cx.update(|window, _| window.refresh());
        bench.cx.run_until_parked();
        bench.read(|library| library.built) - before
    };
    let rows = once(&mut bench);
    assert!(rows > 5 && rows <= most, "{rows} rows");

    // From one end to the other, and back.
    easel.allow(usize::MAX);
    bench.press("home");
    let first = look(&mut bench);
    bench.press("end");
    let last = look(&mut bench);
    let rows = once(&mut bench);
    assert!(rows > 5 && rows <= most, "{rows} rows");
    bench.press("home");
    assert_eq!(look(&mut bench), first);
    assert_eq!([&*first, &*last], ["box0000", "box4999"]);

    // A file is read once for the picture of the window, and once for its small one. The list may have
    // begun by another model than its first.
    let (read, is_once) = sorted(read.lock().unwrap().clone());
    assert!(is_once && read.len() <= 3, "{read:?}");
    assert!(read.contains(&first) && read.contains(&last), "{read:?}");
    let (made, is_once) = sorted(easel.made());
    assert!(is_once, "{made:?}");
    // Those of the two ends, and of where it began.
    assert!(made.len() <= 3 * most, "{} pictures", made.len());
    let built = bench.read(|library| library.built);
    assert!(built < 100_000, "{built} rows since the start");

    let what = "a folder of five thousand models is listed";
    models::holds(what, took, models::FIVE_THOUSAND_LISTED);
}

/// About a gigabyte and half a minute, nearly all of them for the five million triangles.
#[gpui_kit::test]
fn a_large_model_never_stops_the_window(cx: &mut TestAppContext) {
    cx.update(|cx| gpui_design_system::init(Identity::new("Kassets"), cx));
    let home = tempfile::tempdir().unwrap();
    let is_read = Arc::new(AtomicBool::new(false));
    let told = is_read.clone();
    let loader = running_with(&home, move || told.store(true, Ordering::Release));
    let mut bench = bench_at(home, loader, None, cx);
    // One picture for each turn.
    bench.calm(true);
    let empty = bench.folder("empty", &[]);

    let (across, along) = models::FIVE_MILLION;
    let sheet = (2 * across * along) as usize;
    for (name, parts, triangles) in [
        ("sheet.glb", 1, sheet),
        (
            "posts.glb",
            models::TEN_THOUSAND_PARTS,
            12 * models::TEN_THOUSAND_PARTS,
        ),
        ("stack.kasset", models::STACK_PARTS, models::STACK_TRIANGLES),
    ] {
        let folder = bench.folder(&name.replace('.', " "), &[]);
        // As the list gives its paths.
        let folder = fs::canonicalize(folder).unwrap();
        let path = folder.join(name);
        // A small one goes before it, for a picture to be there.
        match name {
            "stack.kasset" => {
                fs::write(folder.join("a.kasset"), a_script("1")).unwrap();
                fs::write(&path, models::STACK).unwrap();
            }
            _ => {
                models::write(&models::posts(1), &folder.join("a.glb"));
                let model = match name {
                    "sheet.glb" => models::sheet(models::FIVE_MILLION),
                    _ => models::posts(models::TEN_THOUSAND_PARTS),
                };
                models::write(&model, &path);
            }
        }
        bench.open(&folder);
        if name == "stack.kasset" {
            bench.wait("the question", Bench::is_asked_to_run);
            bench.settle();
            bench.click("run-scripts");
        }
        bench.wait("the small one", |bench| {
            bench.shown().as_deref() == Some("a")
        });
        bench.settle();

        // The model turns while the other one is read.
        is_read.store(false, Ordering::Release);
        let draws = bench.draws();
        let (start, mut last) = (Instant::now(), Instant::now());
        let mut longest = Duration::ZERO;
        bench.tap("down");
        loop {
            turn(&mut bench);
            longest = longest.max(last.elapsed());
            last = Instant::now();
            if is_read.load(Ordering::Acquire) {
                break;
            }
            let is_late = start.elapsed() > models::FIVE_MILLION_READ;
            assert!(!is_late, "{name} is never read");
        }
        // The window takes it: what is long to know of it is known already.
        bench.library.update(&mut bench.cx, Library::answered);
        longest = longest.max(last.elapsed());
        let took = start.elapsed();
        let draws = bench.draws() - draws;
        assert_eq!(bench.chosen().as_ref(), Some(&path));
        assert_eq!(bench.shown().as_deref(), Some("a"));
        let known = bench.read(|library| {
            let loaded = library.loader.last(library.folder()?, &path)?;
            Some((loaded.facts.parts.len(), loaded.facts.triangles))
        });
        assert_eq!(known, Some((parts, triangles)), "{:?}", bench.told());
        // It is given up at the first step of its way to the card.
        bench.open(&empty);

        // Were it read by the thread of the window, there would be one image, once it is there.
        let what = format!("{name}, read in {took:.1?} while {draws} images are drawn, stops for");
        models::holds(&what, longest, models::BETWEEN_IMAGES);
        let least = if name == "sheet.glb" {
            models::IMAGES
        } else {
            1
        };
        assert!(draws >= least, "{draws} images");
    }
}
