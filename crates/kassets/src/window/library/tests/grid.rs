//! The list with its pictures, and the grid. What makes the pictures is false: they are grey, and a
//! test says how many are made.

use std::sync::atomic::{AtomicBool, Ordering};

use gpui_kit::Bounds;
use kassets_core::facts::Size;
use kassets_render::thumbnails::{Cache, HEIGHT, Made, Maker, Reason, Thumbnail, WIDTH};
use kassets_render::{Filter, Picture};

use super::*;

/// What is made, and how many more may be. A model called `walk` has no shape.
#[derive(Default)]
pub(super) struct Easel {
    state: Mutex<(Vec<String>, usize)>,
    changed: Condvar,
    /// How the textures of the last one look.
    pub(super) sharp: AtomicBool,
}

impl Easel {
    pub(super) fn allow(&self, more: usize) {
        let mut state = self.state.lock().unwrap();
        state.1 = state.1.saturating_add(more);
        self.changed.notify_all();
    }

    /// The names of the models in the order their pictures were made.
    pub(super) fn made(&self) -> Vec<String> {
        self.state.lock().unwrap().0.clone()
    }
}

struct Painter(Arc<Easel>);

impl Maker for Painter {
    fn make(
        &mut self,
        _: &Folder,
        path: &Path,
        textures: Filter,
        go_on: &dyn Fn() -> bool,
    ) -> Made {
        let state = self.0.state.lock().unwrap();
        let is_shut = |state: &mut (Vec<String>, usize)| state.1 == 0;
        let waited = (self.0.changed).wait_timeout_while(state, TOO_LONG, is_shut);
        let (mut state, waited) = waited.unwrap();
        if waited.timed_out() {
            return Made::GivenUp;
        }
        state.1 -= 1;
        drop(state);
        if !go_on() {
            return Made::GivenUp;
        }
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        self.0.state.lock().unwrap().0.push(name.clone());
        self.0
            .sharp
            .store(textures == Filter::Sharp, Ordering::Relaxed);
        let picture = Picture {
            width: WIDTH,
            height: HEIGHT,
            rgba: vec![128; (WIDTH * HEIGHT * 4) as usize],
        };
        let picture = match name.as_str() {
            "walk" => Thumbnail::Unshown {
                reason: Reason::AnimationOnly,
                what: "it only moves".into(),
            },
            _ => Thumbnail::Picture(Arc::new(picture)),
        };
        let is_shown = matches!(picture, Thumbnail::Picture(_));
        let size = is_shown.then_some(Size {
            width: 1.0,
            depth: 1.0,
            height: 1.0,
        });
        Made::Right(picture, size, Sources::default())
    }
}

/// A bench with pictures. `cache` is where they are kept: without it, only those in sight are made.
pub(super) fn easel_bench(cache: Option<&Path>, cx: &mut TestAppContext) -> (Bench, Arc<Easel>) {
    let loader = Loader::new(Limits::default(), 1 << 30, || {}).unwrap();
    easel_with(loader, cache, cx)
}

/// The same, with what reads the models.
pub(super) fn easel_with(
    loader: Loader,
    cache: Option<&Path>,
    cx: &mut TestAppContext,
) -> (Bench, Arc<Easel>) {
    let easel = Arc::new(Easel::default());
    let cache = cache.map(|path| Cache::new(path.to_owned(), 1 << 30, SystemTime::now));
    let painter = Painter(easel.clone());
    let thumbnails = Thumbnails::with_maker(cache, 96 << 20, painter, || {}).unwrap();
    let mut bench = bench_of(loader, Some(thumbnails), cx);
    bench.cx.update(|window, _| window.activate_window());
    (bench, easel)
}

pub(super) fn name(index: usize) -> String {
    format!("m{index:05}")
}

impl Bench {
    /// Opens a folder of that many models, which are not on the disk. The first one is said not to
    /// be readable: the pictures wait for nothing more.
    pub(super) fn fill(&mut self, count: usize) -> PathBuf {
        let (say, folder) = self.slow_folder();
        let names = (0..count).map(|index| format!("{}.glb", name(index)));
        say.try_send(found(&folder, names)).unwrap();
        drop(say);
        self.settle();
        self.catch_up("the first model");
        folder
    }

    /// Until the model that is looked at is there, or cannot be.
    pub(super) fn catch_up(&mut self, what: &str) {
        self.wait(what, |bench| {
            let chosen = bench.read(|library| library.rows.chosen().cloned());
            chosen.is_some_and(|place| bench.read(|library| library.rows.mark(&place).is_some()))
        });
        self.settle();
    }

    pub(super) fn wait_for_pictures(&mut self, what: &str, ready: impl Fn(&Self) -> bool) {
        let start = Instant::now();
        while !ready(self) {
            assert!(start.elapsed() < TOO_LONG, "{what}");
            thread::sleep(Duration::from_millis(5));
            self.library.update(&mut self.cx, Library::woken);
            self.pass(16);
        }
        self.settle();
    }

    pub(super) fn bounds(&mut self, id: &str) -> Bounds<Pixels> {
        let id = SharedString::from(id.to_owned());
        self.cx.update(|window, _| window.find(id).bounds())
    }

    pub(super) fn item(&mut self, folder: &Path, index: usize) -> Bounds<Pixels> {
        let path = folder.join(format!("{}.glb", name(index)));
        self.bounds(&format!("model-{}", path.display()))
    }

    /// What the tile of a model says under its name.
    pub(super) fn apart(&mut self, file: &Path) -> Option<String> {
        let id = format!("model-{}-apart", file.display());
        self.sees(&id).then(|| self.label(&id))
    }

    fn is_grid(&self) -> bool {
        self.read(|library| library.widths.is_grid())
    }

    /// The index of the chosen model.
    fn at(&self) -> usize {
        self.read(|library| library.rows.chosen_index()).unwrap()
    }

    /// Gives the library this width with the mouse.
    fn drag_line(&mut self, to: f32) {
        let to = f32::from(self.bounds("library-pane").left()) + to;
        let from = self.bounds("library-handle").center();
        let (button, none) = (MouseButton::Left, Modifiers::none());
        self.cx.simulate_mouse_down(from, button, none);
        for step in 1..=4 {
            let x = from.x + (px(to) - from.x) * (step as f32 / 4.0);
            self.cx.simulate_mouse_move(point(x, from.y), button, none);
            self.cx.run_until_parked();
        }
        self.cx
            .simulate_mouse_up(point(px(to), from.y), button, none);
        self.settle();
    }

    /// The chosen model is whole in the list.
    #[track_caller]
    fn sees_chosen(&mut self, folder: &Path) {
        let index = self.at();
        let (list, item) = (self.bounds("models"), self.item(folder, index));
        let is_in = item.top() >= list.top() - px(1.0) && item.bottom() <= list.bottom() + px(1.0);
        assert!(is_in, "{item:?} is not in {list:?}");
    }
}

#[gpui_kit::test]
fn the_column_becomes_a_grid_when_it_is_wide(cx: &mut TestAppContext) {
    let (mut bench, _easel) = easel_bench(None, cx);
    let folder = bench.fill(30);
    let pane = |bench: &mut Bench| f32::from(bench.bounds("library-pane").size.width);
    let is_list = |bench: &mut Bench| {
        let (first, second) = (bench.item(&folder, 0), bench.item(&folder, 1));
        f32::from(first.size.height) == ROW && (second.top() - first.bottom()).abs() < px(0.5)
    };
    let is_in_lines = |bench: &mut Bench| {
        let (first, second) = (bench.item(&folder, 0), bench.item(&folder, 1));
        f32::from(first.size.height) > 100.0 && second.top() == first.top()
    };
    assert!(is_list(&mut bench) && !bench.is_grid());
    assert_eq!(pane(&mut bench), 320.0);

    bench.press("g");
    assert!(bench.is_grid() && is_in_lines(&mut bench));
    assert!(pane(&mut bench) >= 400.0);
    let view = f32::from(bench.bounds("library-rest").size.width);
    assert!(view >= widths::LEAST_VIEW, "{view}");
    // The button does what the key does.
    bench.click("layout");
    assert!(is_list(&mut bench));
    assert_eq!(pane(&mut bench), 320.0);

    // By the line. Each keeps the width it was given.
    bench.drag_line(500.0);
    assert!(bench.is_grid() && is_in_lines(&mut bench));
    let wide = pane(&mut bench);
    assert!((wide - 500.0).abs() < 3.0, "{wide}");
    bench.press("g");
    assert_eq!(pane(&mut bench), 320.0);
    bench.press("g");
    assert_eq!(pane(&mut bench), wide);
    bench.drag_line(280.0);
    assert!(is_list(&mut bench) && !bench.is_grid());
    bench.press("g");
    assert_eq!(pane(&mut bench), wide);

    // It is a letter for the search.
    bench.press("ctrl-f");
    bench.write("g");
    assert!(bench.is_grid());
    assert_eq!(bench.typed(), "g");
}

#[gpui_kit::test]
fn there_is_no_grid_without_pictures(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let folder = bench.folder("opened", &["a.glb", "b.glb"]);
    bench.open(&folder);
    bench.press("g");
    assert!(!bench.is_grid() && !bench.sees("layout"));
    bench.drag_line(600.0);
    assert!(!bench.is_grid());
    let row = bench.bounds(&format!("model-{}", folder.join("a.glb").display()));
    assert_eq!(f32::from(row.size.height), ROW);
}

#[gpui_kit::test]
fn the_chosen_model_stays_in_sight_when_the_layout_changes(cx: &mut TestAppContext) {
    let (mut bench, _easel) = easel_bench(None, cx);
    let folder = bench.fill(400);
    let choose = |index| {
        move |library: &mut Library, cx: &mut Context<Library>| {
            library.choose(index, How::Alone, cx)
        }
    };
    for index in [237, 399, 3] {
        bench.library.update(&mut bench.cx, choose(index));
        bench.settle();
        bench.sees_chosen(&folder);
        for _ in 0..2 {
            bench.press("g");
            assert_eq!(bench.at(), index);
            bench.sees_chosen(&folder);
        }
        bench.drag_line(620.0);
        bench.sees_chosen(&folder);
        // Another number of tiles on a line.
        bench.drag_line(420.0);
        bench.sees_chosen(&folder);
        bench.drag_line(320.0);
        bench.sees_chosen(&folder);
    }

    // Behind a tab, the list keeps its place.
    bench.press("enter");
    assert_eq!(bench.tabs().1, 1);
    bench.press("ctrl-w");
    bench.sees_chosen(&folder);
}

#[gpui_kit::test]
fn pictures_in_sight_are_asked_for_first(cx: &mut TestAppContext) {
    let kept = tempfile::tempdir().unwrap();
    let (mut bench, easel) = easel_bench(Some(kept.path()), cx);
    let folder = bench.fill(120);
    easel.allow(5);
    bench.wait_for_pictures("the first ones", |_| easel.made().len() == 5);
    let first: Vec<_> = (0..5).map(name).collect();
    assert_eq!(easel.made(), first);

    // The one after them has begun. Those that come into sight then go before all the others.
    bench.press("end");
    bench.catch_up("the last model");
    let list = bench.bounds("models");
    let top = (0..120).rev().take_while(|index| {
        let path = folder.join(format!("{}.glb", name(*index)));
        let id = format!("model-{}", path.display());
        bench.sees(&id) && bench.bounds(&id).bottom() > list.top()
    });
    let top = top.last().expect("the last ones are in sight");
    assert!(top > 80, "{top}");
    easel.allow(6);
    bench.wait_for_pictures("the last ones", |_| easel.made().len() >= 10);
    let after: Vec<_> = (easel.made()[5..].iter())
        .filter(|made| **made != name(5))
        .take(4)
        .cloned()
        .collect();
    // One that was being looked for as the list went by may still be before them.
    let seen: Vec<_> = after.iter().filter(|made| **made >= name(top)).collect();
    let expected: Vec<_> = (top..top + seen.len()).map(name).collect();
    assert!(seen.len() >= 3, "{after:?}");
    assert_eq!(seen, expected.iter().collect::<Vec<_>>());

    // All the others come once nothing is left in sight.
    easel.allow(1_000);
    bench.wait_for_pictures("all of them", |_| easel.made().len() >= 120);
    let seen = |name: &String| easel.made().iter().position(|made| made == name);
    assert!(seen(&name(119)) < seen(&name(50)));

    // In the tab of a model nothing of the list is asked for.
    bench.press("enter");
    let asked = bench.read(|library| library.pictures.as_ref().unwrap().asked().len());
    assert_eq!(asked, 0);
    bench.press("ctrl-w");
    let asked = bench.read(|library| library.pictures.as_ref().unwrap().asked().len());
    assert!(asked > 5);
}

#[gpui_kit::test]
fn a_grid_is_moved_in_with_the_arrows(cx: &mut TestAppContext) {
    let (mut bench, _easel) = easel_bench(None, cx);
    let folder = bench.fill(50);
    // A list has no left nor right: they are for the picture.
    bench.press("right");
    assert_eq!(bench.at(), 0);
    bench.press("g");
    let top = bench.item(&folder, 0).top();
    let columns = (1..10).find(|index| bench.item(&folder, *index).top() > top);
    let columns = columns.unwrap();
    assert!(columns > 1);
    for (key, index) in [
        ("right", 1),
        ("down", 1 + columns),
        ("left", columns),
        ("left", columns - 1),
        ("up", columns - 1),
        ("home", 0),
        ("end", 49),
        ("right", 49),
    ] {
        bench.press(key);
        assert_eq!(bench.at(), index, "{key}");
        bench.sees_chosen(&folder);
    }
    bench.press("enter");
    assert_eq!(bench.tabs(), (vec![name(49)], 1));
}

#[gpui_kit::test]
fn several_models_are_chosen_in_the_grid(cx: &mut TestAppContext) {
    let (mut bench, _easel) = easel_bench(None, cx);
    let folder = bench.fill(50);
    let at = |index: usize| folder.join(format!("{}.glb", name(index)));
    let count = |bench: &Bench| bench.read(|library| library.rows.count_chosen());
    bench.press("g");
    bench.press("shift-right");
    bench.press("shift-right");
    assert_eq!((count(&bench), bench.at()), (3, 2));
    // Without Shift there is one again, also when the keys cannot go further.
    bench.press("home");
    assert_eq!((count(&bench), bench.at()), (1, 0));
    bench.press("ctrl-a");
    assert_eq!((count(&bench), bench.at()), (50, 0));
    bench.press("left");
    assert_eq!((count(&bench), bench.at()), (1, 0));
    // Ctrl is for the mouse.
    bench.press("ctrl-right");
    assert_eq!((count(&bench), bench.at()), (1, 0));

    bench.click_with(&at(2), Modifiers::control());
    assert_eq!((count(&bench), bench.at()), (2, 2));
    bench.click_with(&at(4), Modifiers::shift());
    assert_eq!((count(&bench), bench.at()), (3, 4));

    // From the grid to the list, they are still chosen.
    bench.press("ctrl-a");
    bench.press("g");
    assert_eq!((count(&bench), bench.at()), (50, 4));
    bench.press("escape");
    assert_eq!((count(&bench), bench.at()), (1, 4));
}

#[gpui_kit::test]
fn the_list_stays_when_one_is_taken_out(cx: &mut TestAppContext) {
    let (mut bench, _easel) = easel_bench(None, cx);
    let folder = bench.fill(400);
    let at = |index: usize| folder.join(format!("{}.glb", name(index)));
    let choose = |library: &mut Library, cx: &mut Context<Library>| {
        library.choose(200, How::Also, cx);
    };
    bench.library.update(&mut bench.cx, choose);
    bench.catch_up("the second one");
    let scrolled = |bench: &Bench| bench.read(|library| library.list.scrolled());
    let before = scrolled(&bench);
    assert!(before > 0.0);
    // The keys go to the first model, out of sight.
    bench.click_with(&at(200), Modifiers::control());
    bench.catch_up("the first model");
    assert_eq!((bench.at(), scrolled(&bench)), (0, before));
    // They then show where they are.
    bench.press("down");
    assert_eq!(bench.at(), 0);
    bench.sees_chosen(&folder);
}

#[gpui_kit::test]
fn only_what_is_in_sight_is_built(cx: &mut TestAppContext) {
    let (mut bench, easel) = easel_bench(None, cx);
    easel.allow(usize::MAX);
    let folder = bench.fill(10_000);
    let once = |bench: &mut Bench| {
        let before = bench.read(|library| library.built);
        bench.cx.update(|window, _| window.refresh());
        bench.cx.run_until_parked();
        bench.read(|library| library.built) - before
    };
    let rows = once(&mut bench);
    assert!(rows > 5 && rows <= 600 / ROW as usize + 4, "{rows} rows");
    bench.press("g");
    let tile = bench.item(&folder, 0);
    let columns = (bench.bounds("models").size.width / tile.size.width) as usize;
    let lines = (600.0 / f32::from(tile.size.height)) as usize + 1;
    let tiles = once(&mut bench);
    let most = columns * (lines + 4);
    assert!(tiles > columns && tiles <= most, "{tiles} tiles");

    // Far down, screen after screen: only what is near stays an image of the window.
    bench.calm(true);
    let coming = |library: &Library| {
        let pictures = library.pictures.as_ref().unwrap();
        pictures.has_awaited()
    };
    for page in 1..=12 {
        let choose = |library: &mut Library, cx: &mut Context<Library>| {
            library.choose(page * 800, How::Alone, cx);
        };
        bench.library.update(&mut bench.cx, choose);
        bench.catch_up("the model of the page");
        bench.wait_for_pictures(&format!("page {page}"), |bench| !bench.read(coming));
    }
    bench.cx.update(|window, _| window.refresh());
    bench.cx.run_until_parked();
    let (made, kept) = bench.read(|library| {
        let pictures = library.pictures.as_ref().unwrap();
        (pictures.made.clone(), pictures.kept())
    });
    assert!(made.len() > most + 64, "{} images", made.len());
    assert!(kept.len() <= most + 64, "{} images", kept.len());
    let is_there = |bench: &mut Bench, image: &Arc<gpui_kit::RenderImage>| {
        let id = image.id;
        let window = |window: &mut Window, _: &mut App| window.has_image_frame_atlas_entry(id, 0);
        bench.cx.update(window)
    };
    let held = made.iter().filter(|image| is_there(&mut bench, image));
    let held = held.count();
    assert!(held > 0 && held <= kept.len(), "{held} images are held");
    assert!(bench.read(|library| library.built) < 100_000);
}

#[gpui_kit::test]
fn a_picture_that_comes_fades_in(cx: &mut TestAppContext) {
    let (mut bench, easel) = easel_bench(None, cx);
    bench.fill(3);
    let shown = |bench: &Bench| {
        bench.read(|library| {
            let pictures = library.pictures.as_ref().unwrap();
            pictures.made.len()
        })
    };
    assert_eq!(shown(&bench), 0);
    easel.allow(1);
    let start = Instant::now();
    while shown(&bench) == 0 {
        assert!(start.elapsed() < TOO_LONG);
        thread::sleep(Duration::from_millis(5));
        bench.library.update(&mut bench.cx, Library::woken);
        bench.cx.run_until_parked();
    }
    // It asks for the images of its way in, then for nothing.
    let frames = |bench: &mut Bench| bench.cx.update(|window, cx| window.simulate_next_frame(cx));
    assert!(frames(&mut bench) > 0);
    bench.settle();
    assert_eq!(shown(&bench), 1);
    bench.cx.executor().advance_clock(Duration::from_secs(1));
    bench.cx.run_until_parked();
    // One is being made, and turns.
    easel.allow(2);
    bench.wait_for_pictures("the others", |bench| shown(bench) == 3);
    assert_eq!(frames(&mut bench), 0);
}

#[gpui_kit::test]
fn two_models_of_the_same_name_are_told_apart_in_the_grid(cx: &mut TestAppContext) {
    let (mut bench, _easel) = easel_bench(None, cx);
    let files = ["Chair.fbx", "chair.glb", "new/door.glb", "old/door.glb"];
    let folder = bench.folder("opened", &files);
    let [first, second, new, old] = files.map(|file| folder.join(file));
    bench.open(&folder);
    // A row has its folder and its format already.
    assert_eq!(bench.apart(&first), None);
    bench.press("g");
    for (file, said) in [
        (&first, "FBX"),
        (&second, "GLB"),
        (&new, "new"),
        (&old, "old"),
    ] {
        assert_eq!(bench.apart(file).as_deref(), Some(said));
    }
    let label = bench.label(&format!("model-{}", old.display()));
    assert_eq!(label, "door, old");
    // No tile is higher for it, and what it says is in it.
    let tile = bench.bounds(&format!("model-{}", old.display()));
    let said = bench.bounds(&format!("model-{}-apart", old.display()));
    assert!(said.bottom() <= tile.bottom(), "{said:?} in {tile:?}");

    // The others are still in the folder when they are not found.
    bench.press("ctrl-f");
    bench.write("old");
    assert_eq!(bench.names(), ["door"]);
    assert_eq!(bench.apart(&old).as_deref(), Some("old"));

    // In the order of the list: by name, then by path.
    let said = |files: &[&str]| {
        let root = Path::new("/models");
        let mut rows = Rows::default();
        rows.add(
            files
                .iter()
                .map(|file| Row::of(root, root.join(file)))
                .collect(),
        );
        rows.end();
        let rows = (0..rows.len()).filter_map(|index| rows.get(index)?.apart.clone());
        rows.map(|apart| apart.to_string()).collect::<Vec<_>>()
    };
    // Both, only for the one that needs it.
    assert_eq!(
        said(&["a/door.fbx", "a/door.glb", "b/door.glb"]),
        ["FBX", "a · GLB", "b"]
    );
    assert_eq!(
        said(&["a/doors/door.glb", "b/doors/door.glb", "c/door.glb"]),
        ["a/doors", "b/doors", "c"]
    );
    // One of them directly in the opened folder.
    assert_eq!(said(&["a/door.glb", "door.glb"]), ["a", "models"]);
}

#[gpui_kit::test]
fn a_name_that_is_alone_says_nothing_more(cx: &mut TestAppContext) {
    let (mut bench, _easel) = easel_bench(None, cx);
    let folder = bench.folder("opened", &["chair.glb", "old/chair_02.glb"]);
    bench.open(&folder);
    bench.press("g");
    for (file, name) in [("chair.glb", "chair"), ("old/chair_02.glb", "chair_02")] {
        let file = folder.join(file);
        assert_eq!(bench.apart(&file), None);
        assert_eq!(bench.label(&format!("model-{}", file.display())), name);
    }
}
