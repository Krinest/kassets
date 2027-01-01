//! The list as the folder changes. What the watch says is said by the test, and the disk is a real
//! one where the list is compared with it. The time is the one of the window.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicUsize, Ordering};

use kassets_core::facts::Size;
use kassets_core::watch::{Changes, Unwatched};
use kassets_render::thumbnails::{HEIGHT, Made, Maker, Thumbnail, WIDTH};
use kassets_render::{Filter, Picture};

use super::super::again::PATIENCE;
use super::again::{came, left, saved};
use super::grid::{easel_bench, name};
use super::*;
use crate::window::rows::MADE;

impl Bench {
    /// Those that are not there have waited enough, and have left.
    pub(super) fn wait_for_the_absent(&mut self) {
        self.pass(PATIENCE.as_millis() as u64);
        self.settle();
    }

    pub(super) fn foot(&self) -> String {
        let foot = self.read(Library::foot);
        foot.unwrap_or_default().to_string()
    }

    /// The window is left for another one, then has the focus again.
    fn comes_back(&mut self) {
        self.cx.deactivate_window();
        self.settle();
        self.cx.update(|window, _| window.activate_window());
        self.cx.run_until_parked();
    }

    fn category(&mut self) -> (String, String) {
        (self.label("line-name"), self.label("category"))
    }
}

fn all(folder: &Path, names: impl IntoIterator<Item = String>) -> BTreeSet<PathBuf> {
    names.into_iter().map(|name| folder.join(name)).collect()
}

#[gpui_kit::test]
fn a_new_model_comes_in_the_list_in_its_place(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let folder = bench.folder("opened", &["a.glb", "c.glb"]);
    bench.open(&folder);
    bench.folder("opened", &["B.glb", "lamps/d.glb", "notes.txt"]);
    bench.changed(&came(&folder.join("B.glb")));
    // It is on its way in.
    let arrived = bench.read(|library| library.rows.get(1).and_then(|row| row.arrived));
    assert!(arrived.is_some());
    bench.changed(&came(&folder.join("lamps/d.glb")));
    bench.changed(&came(&folder.join("maps/paint.png")));
    bench.settle();
    // By category, then by name.
    assert_eq!(bench.names(), ["d", "a", "B", "c"]);
    assert_eq!(bench.count(), "4");
    assert_eq!(bench.chosen(), Some(folder.join("a.glb")));

    // Each has its category, one that was not there too.
    bench.press("down");
    assert_eq!(bench.category(), ("B".into(), "Opened".into()));
    bench.press("home");
    assert_eq!(bench.category(), ("d".into(), "Lamps".into()));

    // While something is looked for, it comes if it is found.
    bench.press("ctrl-f");
    bench.write("lamp");
    assert_eq!(bench.names(), ["d"]);
    for file in ["e.glb", "lamps/f.glb"] {
        bench.changed(&came(&folder.join(file)));
    }
    bench.settle();
    assert_eq!(bench.names(), ["d", "f"]);
}

#[gpui_kit::test]
fn a_model_taken_away_leaves_the_list(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.calm(true);
    let folder = bench.folder("opened", &["a.glb"]);
    let file = folder.join("b.glb");
    let put = || fs::copy(demo().join("chair_simple.glb"), &file).unwrap();
    put();
    bench.open(&folder);
    bench.press("down");
    bench.wait("the picture", |bench| bench.shown().is_some());
    bench.press("enter");
    bench.press("ctrl-tab");
    bench.press("up");
    bench.wait("the other one", |bench| bench.told().is_some());
    bench.click_tab("tabs-1");
    bench.wait("the picture in its tab", |bench| bench.shown().is_some());
    bench.settle();

    // Taken away and written again: it never left.
    fs::remove_file(&file).unwrap();
    bench.changed(&left(&file));
    bench.wait("the error", Bench::holds_an_error);
    bench.pass(2_000);
    put();
    bench.changed(&came(&file));
    bench.wait("the model", |bench| !bench.holds_an_error());
    bench.wait_for_the_absent();
    assert_eq!(bench.names(), ["a", "b"]);
    assert!(!bench.is_gone());

    fs::remove_file(&file).unwrap();
    bench.changed(&left(&file));
    bench.wait("the error", Bench::holds_an_error);
    assert_eq!(bench.names(), ["a", "b"]);
    bench.wait_for_the_absent();
    assert_eq!(bench.names(), ["a"]);
    assert_eq!(bench.count(), "1");
    // Its tab stays, and says it.
    assert_eq!(bench.tabs(), (vec!["b".to_owned()], 1));
    assert!(bench.is_gone() && bench.sees("line-lost"));

    // It is back, much later.
    bench.pass(60_000);
    put();
    bench.changed(&came(&file));
    bench.wait("the model", |bench| !bench.is_gone());
    bench.settle();
    assert_eq!(bench.names(), ["a", "b"]);
    assert_eq!(bench.category(), ("b".into(), "Opened".into()));
    assert!(!bench.sees("line-lost"));
}

#[gpui_kit::test]
fn the_chosen_model_leaves_the_list_once_another_is_chosen(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let folder = bench.folder("opened", &["a.glb", "b.glb", "c.glb", "d.glb"]);
    bench.open(&folder);
    bench.press("down");
    let file = folder.join("b.glb");
    bench.changed(&left(&file));
    bench.wait_for_the_absent();
    assert_eq!(bench.names(), ["a", "b", "c", "d"]);
    assert_eq!(bench.chosen(), Some(file.clone()));
    assert!(bench.sees("line-lost") && !bench.sees("category"));
    // It is back, then gone again.
    bench.changed(&came(&file));
    bench.settle();
    assert!(!bench.sees("line-lost") && bench.sees("category"));
    bench.changed(&left(&file));
    bench.wait_for_the_absent();

    bench.tap("down");
    // The second of two clicks would still be on the same row.
    assert_eq!(bench.names().len(), 4);
    bench.settle();
    assert_eq!(bench.names(), ["a", "c", "d"]);
    assert_eq!(bench.chosen(), Some(folder.join("c.glb")));

    // Of several, those that leave are not chosen any more.
    bench.press("ctrl-a");
    bench.changed(&left(&folder.join("c.glb")));
    bench.wait_for_the_absent();
    assert_eq!(bench.names(), ["a", "d"]);
    assert_eq!(bench.read(|library| library.rows.count_chosen()), 2);
    assert_eq!(bench.chosen(), Some(folder.join("a.glb")));
}

#[gpui_kit::test]
fn a_model_saved_again_has_a_new_picture_in_the_list(cx: &mut TestAppContext) {
    let (mut bench, easel) = easel_bench(None, cx);
    bench.calm(true);
    let folder = bench.folder("opened", &["a.glb", "b.glb"]);
    bench.open(&folder);
    easel.allow(2);
    let images = |bench: &Bench| {
        bench.read(|library| {
            let pictures = library.pictures.as_ref().unwrap();
            (pictures.made.len(), pictures.has_awaited())
        })
    };
    bench.wait_for_pictures("both", |bench| images(bench) == (2, false));

    let file = folder.join("b.glb");
    fs::write(&file, "another model").unwrap();
    bench.changed(&saved(&file));
    let is_being_made = |bench: &Bench| {
        bench.read(|library| {
            let pictures = library.pictures.as_ref().unwrap();
            pictures.is_being_made(&file)
        })
    };
    bench.wait_for_pictures("it begins", is_being_made);
    // The one from before is there meanwhile.
    assert_eq!(images(&bench), (2, false));
    easel.allow(1);
    bench.wait_for_pictures("the new one", |bench| images(bench).0 == 3);
    assert_eq!(easel.made(), ["a", "b", "b"]);
}

const PLACES: &str = "yard.placed.toml";

/// Fails without the places that the script asks for, as its run does, and counts the times.
struct Yard(Arc<AtomicUsize>);

impl Maker for Yard {
    fn make(&mut self, folder: &Folder, _: &Path, _: Filter, _: &dyn Fn() -> bool) -> Made {
        self.0.fetch_add(1, Ordering::Relaxed);
        let places = folder.root().join(PLACES);
        if !places.is_file() {
            return Made::Failed("the file is not found".into());
        }
        let picture = Picture {
            width: WIDTH,
            height: HEIGHT,
            rgba: vec![128; (WIDTH * HEIGHT * 4) as usize],
        };
        let size = Size {
            width: 1.0,
            depth: 1.0,
            height: 1.0,
        };
        let sources = Sources {
            files: vec![places],
            ..Sources::default()
        };
        Made::Right(Thumbnail::Picture(Arc::new(picture)), Some(size), sources)
    }
}

#[gpui_kit::test]
fn a_file_of_places_that_comes_or_goes_makes_the_pictures_again(cx: &mut TestAppContext) {
    let made = Arc::new(AtomicUsize::new(0));
    let thumbnails = Thumbnails::with_maker(None, 96 << 20, Yard(made.clone()), || {}).unwrap();
    let loader = Loader::new(Limits::default(), 1 << 30, || {}).unwrap();
    let mut bench = bench_of(loader, Some(thumbnails), cx);
    bench.calm(true);
    let folder = bench.folder("opened", &["yard.kasset"]);
    let folder = fs::canonicalize(folder).unwrap();
    bench.open(&folder);
    let count = || made.load(Ordering::Relaxed);
    bench.wait_for_pictures("the one that fails", |_| count() > 0);

    let places = folder.join(PLACES);
    let before = count();
    fs::write(&places, "version = 1\n").unwrap();
    bench.changed(&came(&places));
    bench.wait_for_pictures("the one with the places", |_| count() > before);

    let before = count();
    fs::remove_file(&places).unwrap();
    bench.changed(&left(&places));
    bench.wait_for_pictures("the one without them", |_| count() > before);
}

#[gpui_kit::test]
fn a_folder_too_large_to_be_watched_is_compared_when_the_window_comes_back(
    cx: &mut TestAppContext,
) {
    let mut bench = bench(cx);
    bench.cx.update(|window, _| window.activate_window());
    let folder = bench.folder("opened", &["a.glb", "b.glb"]);
    bench.open(&folder);
    assert_eq!(bench.foot(), "");
    bench.changed(&Changes {
        began: true,
        unwatched: Some(Unwatched::Limit),
        ..Changes::default()
    });
    assert!(bench.foot().starts_with("Too many folders to be watched"));

    bench.folder("opened", &["c.glb"]);
    fs::remove_file(folder.join("b.glb")).unwrap();
    bench.settle();
    assert_eq!(bench.names(), ["a", "b"]);
    bench.comes_back();
    assert_eq!(bench.names(), ["a", "b", "c"]);
    bench.wait_for_the_absent();
    assert_eq!(bench.names(), ["a", "c"]);

    // Twice in a row, the second time waits for its turn, and is not forgotten.
    bench.comes_back();
    bench.folder("opened", &["d.glb"]);
    bench.comes_back();
    assert_eq!(bench.names(), ["a", "c"]);
    bench.pass(5_000);
    assert_eq!(bench.names(), ["a", "c", "d"]);
    // Then nothing is asked for.
    bench.folder("opened", &["e.glb"]);
    bench.pass(60_000);
    assert_eq!(bench.names(), ["a", "c", "d"]);
}

#[gpui_kit::test]
fn what_is_looked_at_does_not_move(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let folder = bench.fill(400);
    let choose = |library: &mut Library, cx: &mut Context<Library>| {
        library.choose(200, How::Alone, cx);
    };
    bench.library.update(&mut bench.cx, choose);
    bench.catch_up("the chosen one");
    let models = |range: std::ops::Range<usize>| range.map(|index| format!("{}.glb", name(index)));
    let top = bench.item(&folder, 200).top();
    bench.changed(&Changes {
        added: all(&folder, (0..30).map(|index| format!("a{index}.glb"))),
        removed: all(&folder, models(0..40)),
        ..Changes::default()
    });
    bench.settle();
    assert_eq!(bench.item(&folder, 200).top(), top);
    bench.wait_for_the_absent();
    assert_eq!(bench.read(|library| library.rows.chosen_index()), Some(190));
    assert_eq!(bench.item(&folder, 200).top(), top);

    // The chosen one is out of sight: the first in sight stays, then the one after it.
    let at = 90.0 * ROW + 10.0;
    bench.read(|library| library.list.scroll_to(at));
    bench.cx.update(|window, _| window.refresh());
    bench.settle();
    let first = bench.read(|library| library.rows.get(library.list.first()).unwrap().number);
    assert_eq!(first, 100);
    let top = bench.item(&folder, 100).top();
    bench.changed(&Changes {
        added: all(&folder, (30..35).map(|index| format!("a{index}.glb"))),
        removed: all(&folder, models(50..52)),
        ..Changes::default()
    });
    bench.wait_for_the_absent();
    assert_eq!(bench.item(&folder, 100).top(), top);
    bench.changed(&Changes {
        removed: all(&folder, models(60..63).chain(models(100..102))),
        ..Changes::default()
    });
    bench.wait_for_the_absent();
    assert_eq!(bench.item(&folder, 102).top(), top);
    assert_eq!(bench.chosen(), Some(folder.join("m00200.glb")));
}

#[gpui_kit::test]
fn hundreds_that_come_and_go_together_end_right(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let old = |range: std::ops::Range<usize>| range.map(|index| format!("f{index:03}.glb"));
    let new = |range: std::ops::Range<usize>| range.map(|index| format!("g{index:03}.glb"));
    let files: Vec<String> = old(0..300).collect();
    let files: Vec<&str> = files.iter().map(String::as_str).collect();
    let folder = bench.folder("opened", &files);
    bench.open(&folder);
    bench.press("end");
    for file in all(&folder, old(0..150)) {
        fs::remove_file(file).unwrap();
    }
    for file in all(&folder, new(0..150)) {
        fs::write(file, "not a model").unwrap();
    }

    MADE.set(0);
    for part in [0..70, 70..140] {
        bench.changed(&Changes {
            added: all(&folder, new(part.clone())),
            removed: all(&folder, old(part)),
            ..Changes::default()
        });
        bench.pass(100);
    }
    // The end of it was lost.
    bench.changed(&Changes {
        list_again: true,
        ..Changes::default()
    });
    bench.wait_for_the_absent();
    let expected: Vec<String> = old(150..300).chain(new(0..150)).collect();
    let expected: Vec<&str> = expected.iter().map(|name| &name[..4]).collect();
    assert_eq!(bench.names(), expected);
    assert_eq!(bench.count(), "300");
    // Only those that came were prepared, once each.
    assert_eq!(MADE.get(), 150);
}

#[gpui_kit::test]
fn one_more_among_ten_thousand_prepares_only_itself(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let folder = bench.fill(10_000);
    MADE.set(0);
    let file = folder.join("m05000b.glb");
    bench.changed(&came(&file));
    bench.settle();
    assert_eq!(bench.read(|library| library.rows.total()), 10_001);
    bench.changed(&left(&file));
    bench.wait_for_the_absent();
    assert_eq!(bench.read(|library| library.rows.total()), 10_000);
    assert_eq!(MADE.get(), 1);

    // At rest, no image is asked for.
    bench.pass(60_000);
    let frames = bench.cx.update(|window, cx| window.simulate_next_frame(cx));
    assert_eq!(frames, 0);
}

#[gpui_kit::test]
fn a_folder_that_goes_away_does_not_empty_the_list(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.cx.update(|window, _| window.activate_window());
    let folder = bench.folder("opened", &["a.glb", "b.glb"]);
    bench.open(&folder);
    let away = folder.with_file_name("away");
    fs::rename(&folder, &away).unwrap();
    bench.changed(&Changes {
        removed: all(&folder, ["a.glb", "b.glb"].map(Into::into)),
        gone: true,
        ..Changes::default()
    });
    bench.wait_for_the_absent();
    assert_eq!(bench.names(), ["a", "b"]);
    assert_eq!(bench.foot(), "The folder is not there any more.");
    bench.comes_back();
    assert_eq!(bench.names(), ["a", "b"]);

    fs::rename(&away, &folder).unwrap();
    fs::rename(folder.join("b.glb"), folder.join("c.glb")).unwrap();
    bench.pass(5_000);
    bench.comes_back();
    bench.wait_for_the_absent();
    assert_eq!(bench.names(), ["a", "c"]);
    assert_eq!(bench.foot(), "");
}

#[gpui_kit::test]
fn it_follows_the_models_that_come_and_go(cx: &mut TestAppContext) {
    let (mut bench, _easel) = easel_bench(None, cx);
    let folder = bench.folder("opened", &["a.glb", "new/door.glb"]);
    bench.open(&folder);
    bench.press("g");
    let (new, old) = (folder.join("new/door.glb"), folder.join("old/door.glb"));
    assert_eq!(bench.apart(&new), None);
    bench.changed(&came(&old));
    bench.settle();
    assert_eq!(bench.apart(&new).as_deref(), Some("new"));
    assert_eq!(bench.apart(&old).as_deref(), Some("old"));
    bench.changed(&left(&old));
    bench.wait_for_the_absent();
    assert_eq!(bench.apart(&new), None);
}
