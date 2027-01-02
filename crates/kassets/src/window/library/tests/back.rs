//! What comes back when the window is closed and started again.

use gpui_kit::{ScrollDelta, ScrollEvent, WindowBounds};
use kassets_core::state::{Aim, FolderState, Look, Tab, WindowState};

use super::again::came;
use super::grid::easel_bench;
use super::*;
use crate::window::library::back::bounds;
use crate::window::tests::difference;

impl Bench {
    /// Closes the window at once, and does what the end of the process does.
    pub(super) fn close(self) -> TempDir {
        let Self {
            library,
            mut cx,
            home,
            keeper,
            ..
        } = self;
        let gone = library.downgrade();
        drop(library);
        cx.update(|window, _| window.remove_window());
        cx.run_until_parked();
        assert!(gone.upgrade().is_none(), "something holds the library");
        keeper.end();
        home
    }

    /// The same for a window that closed itself, as `Open again` does.
    pub(super) fn left(self) -> TempDir {
        let Self {
            library,
            mut cx,
            home,
            keeper,
            ..
        } = self;
        let gone = library.downgrade();
        drop(library);
        cx.run_until_parked();
        assert!(gone.upgrade().is_none(), "something holds the library");
        keeper.end();
        home
    }

    /// Long enough for what is still to be written.
    pub(super) fn rest(&mut self) {
        for _ in 0..3 {
            self.pass(1_000);
        }
    }

    /// What the disk says of a folder.
    fn kept(&self, folder: &Path) -> Option<FolderState> {
        kept(&self.home, folder)
    }

    /// The name of the first model in sight. None at the top of the list.
    fn first_name(&self) -> Option<String> {
        self.read(|library| library.first_in_sight().map(|row| row.name.to_string()))
    }

    fn wheel(&mut self, lines: f32) {
        self.cx.simulate_event(ScrollEvent {
            position: point(px(300.0), px(400.0)),
            delta: ScrollDelta::Lines(point(0.0, -lines)),
            ..ScrollEvent::default()
        });
        self.settle();
    }
}

pub(super) fn kept(home: &TempDir, folder: &Path) -> Option<FolderState> {
    let root = fs::canonicalize(folder).unwrap();
    state::folder(&state_in(home), &root).unwrap()
}

/// As if a window had left it so.
fn leave(home: &TempDir, folder: &Path, left: &FolderState) {
    let root = fs::canonicalize(folder).unwrap();
    state::keep_folder(&state_in(home), &root, left).unwrap();
}

fn tab(path: &str) -> Tab {
    Tab {
        path: path.into(),
        look: Look::default(),
    }
}

/// The next start, with a loader that reads nothing before it is let go.
fn next(home: TempDir, cx: &mut TestAppContext) -> (Bench, Reader) {
    let (loader, reader) = reader();
    let mut bench = bench_at(home, loader, None, cx);
    bench.cx.update(|window, _| window.activate_window());
    bench.calm(true);
    (bench, reader)
}

#[gpui_kit::test]
fn tabs_and_cameras_come_back(cx: &mut TestAppContext) {
    let (mut bench, reader, folder) = chairs(&["a", "b", "c"], cx);
    bench.press("4");
    bench.press("l");
    bench.press("enter");
    for key in ["right", "up", "+", "shift-left"] {
        bench.press(key);
    }
    reader.press(&mut bench, "ctrl-tab");
    reader.press(&mut bench, "down");
    let library = bench.looks();
    bench.press("enter");
    for key in ["5", "s", "l"] {
        bench.press(key);
    }
    let second = bench.looks();
    reader.press(&mut bench, "ctrl-shift-tab");
    // Closed before anything could be written.
    bench.tap("right");
    let first = bench.looks();
    let tabs = bench.tabs();
    assert_eq!(tabs, (vec!["a".to_owned(), "b".to_owned()], 1));
    let home = bench.close();

    let (mut bench, reader) = next(home, cx);
    for name in ["a", "b", "c"] {
        reader.open(name, End::Give);
    }
    // Something would move.
    bench.calm(false);
    bench.open(&folder);
    assert_eq!(bench.tabs(), tabs);
    assert!(!bench.sees("models"));
    reader.answers(&mut bench);
    bench.cx.run_until_parked();
    assert_eq!(bench.shown().as_deref(), Some("a"));
    assert_eq!((bench.looks(), bench.named()), (first, None));
    bench.settle();
    assert_eq!(bench.looks(), first);

    // The keys are for the picture, and the others are as they were too.
    bench.calm(true);
    bench.press("4");
    assert_eq!(bench.named(), Some(View::Back));
    reader.press(&mut bench, "ctrl-tab");
    assert_eq!(bench.shown().as_deref(), Some("b"));
    assert_eq!((bench.looks(), bench.named()), (second, Some(View::Left)));
    reader.press(&mut bench, "ctrl-tab");
    assert_eq!(bench.tabs().1, 0);
    assert_eq!(bench.chosen(), Some(folder.join("b.glb")));
    assert_eq!((bench.looks(), bench.named()), (library, Some(View::Back)));

    // Closing one goes back to the one before, as if the window was never closed.
    reader.press(&mut bench, "ctrl-shift-tab");
    reader.press(&mut bench, "ctrl-w");
    assert_eq!(bench.tabs(), (vec!["a".to_owned()], 0));
}

#[gpui_kit::test]
fn each_folder_has_its_own_state(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let files = ["desk.glb", "lamp.glb", "old_lamp.glb"];
    let (one, other) = (bench.folder("one", &files), bench.folder("other", &files));
    bench.open(&one);
    bench.press("ctrl-f");
    bench.write("lamp");
    bench.click(&format!("model-{}", one.join("old_lamp.glb").display()));
    bench.press("enter");
    let left = (vec!["old_lamp".to_owned()], 1);
    assert_eq!(bench.tabs(), left);

    bench.open(&other);
    assert_eq!(bench.tabs(), (Vec::new(), 0));
    assert_eq!((bench.typed(), bench.names().len()), (String::new(), 3));
    bench.press("end");
    bench.open(&one);
    assert_eq!(bench.tabs(), left);
    assert_eq!(bench.typed(), "lamp");
    assert_eq!(bench.names(), ["lamp", "old_lamp"]);
    assert_eq!(bench.chosen(), Some(one.join("old_lamp.glb")));

    // The same at the next start.
    let home = bench.close();
    let loader = Loader::new(Limits::default(), 1 << 30, || {}).unwrap();
    let mut bench = bench_at(home, loader, None, cx);
    bench.open(&other);
    assert_eq!((bench.tabs().0.len(), bench.typed()), (0, String::new()));
    assert_eq!(bench.chosen(), Some(other.join("old_lamp.glb")));
    bench.open(&one);
    assert_eq!((bench.tabs(), bench.typed()), (left, "lamp".to_owned()));
}

#[gpui_kit::test]
fn a_tab_whose_model_is_gone_says_so(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let folder = bench.folder("opened", &["a.glb"]);
    let by_hand = Look {
        yaw: Some(40.0),
        pitch: Some(20.0),
        aim: Some(Aim {
            target: [0.1, 0.4, 0.0],
            distance: 2.5,
            back: None,
            corrected: None,
        }),
        light: Some(10.0),
        ..Look::default()
    };
    let gone = Tab {
        path: "seats/gone.glb".into(),
        look: by_hand,
    };
    let left = FolderState {
        tabs: vec![tab("a.glb"), gone],
        used: vec![None, Some("a.glb".into()), Some("seats/gone.glb".into())],
        ..FolderState::default()
    };
    leave(&bench.home, &folder, &left);
    bench.open(&folder);
    bench.wait("the reason", |bench| bench.told().is_some());
    bench.settle();
    let tabs = (vec!["a".to_owned(), "gone".to_owned()], 2);
    assert_eq!(bench.tabs(), tabs);
    let said = bench.told().unwrap();
    assert!(said.contains("seats/gone.glb"), "{said}");
    assert!(bench.sees("not-shown") && bench.sees("line-lost"));
    // The mouse does not move what is not there: it may come back.
    let middle = point(px(500.0), px(300.0));
    let (button, none) = (MouseButton::Left, Modifiers::none());
    bench.cx.simulate_mouse_down(middle, button, none);
    let aside = middle + point(px(80.0), px(20.0));
    bench.cx.simulate_mouse_move(aside, button, none);
    bench.cx.simulate_mouse_up(aside, button, none);
    bench.rest();
    let now = bench.kept(&folder).unwrap();
    assert_eq!((&now.tabs[1], &now.used), (&left.tabs[1], &left.used));

    // It is one tab among the others.
    bench.press("ctrl-w");
    assert_eq!(bench.tabs(), (vec!["a".to_owned()], 1));
}

#[gpui_kit::test]
fn the_light_of_the_inside_is_found_again_in_a_tab(cx: &mut TestAppContext) {
    let (mut bench, reader, folder) = chairs(&["a", "b"], cx);
    let library = bench.screen.picture();
    bench.press("enter");
    let usual = bench.screen.picture();
    bench.press("shift-i");
    let inside = bench.screen.picture();
    assert!(difference(&usual, &inside) > 0.01, "the light stays");
    // It is of that tab alone.
    reader.press(&mut bench, "ctrl-tab");
    assert_eq!(difference(&library, &bench.screen.picture()), 0.0);
    reader.press(&mut bench, "ctrl-tab");
    assert_eq!(difference(&inside, &bench.screen.picture()), 0.0);
    let home = bench.close();

    let (mut bench, reader) = next(home, cx);
    reader.open("a", End::Give);
    bench.open(&folder);
    reader.answers_and_settles(&mut bench);
    assert_eq!(bench.shown().as_deref(), Some("a"));
    assert_eq!(difference(&inside, &bench.screen.picture()), 0.0);
    bench.press("shift-i");
    assert_eq!(difference(&usual, &bench.screen.picture()), 0.0);
}

#[gpui_kit::test]
fn a_state_that_cannot_be_read_is_put_aside(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let folder = bench.folder("opened", &["a.glb", "b.glb"]);
    leave(&bench.home, &folder, &FolderState::default());
    let state = state_in(&bench.home);
    let folders = state.with_file_name("folders");
    let entry = fs::read_dir(&folders).unwrap().next().unwrap();
    let file = entry.unwrap().path();
    for damaged in [&state, &file] {
        fs::write(damaged, "words = \"cha").unwrap();
    }

    assert_eq!(bench.keeper.window(), WindowState::default());
    bench.open(&folder);
    assert_eq!(bench.names(), ["a", "b"]);
    assert_eq!(bench.tabs(), (Vec::new(), 0));
    assert_eq!(bench.typed(), "");
    // What was in them is still there for who wants it.
    for damaged in [&state, &file] {
        let aside = damaged.with_extension("toml.damaged");
        assert_eq!(fs::read_to_string(aside).unwrap(), "words = \"cha");
    }

    // And all is kept again.
    bench.press("down");
    bench.rest();
    let now = bench.kept(&folder).unwrap();
    assert_eq!(now.chosen, Some("b.glb".into()));
    let root = fs::canonicalize(&folder).unwrap();
    assert_eq!(state::last_folder(&state).unwrap(), Some(root));
}

#[gpui_kit::test]
fn only_the_shown_tab_is_read_at_start(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    cx.update(|cx| gpui_design_system::init(Identity::new("Kassets"), cx));
    let (mut bench, reader) = next(home, cx);
    let folder = bench.folder("opened", &["a.glb", "b.glb", "c.glb", "d.glb", "e.glb"]);
    let left = FolderState {
        tabs: vec![tab("a.glb"), tab("b.glb"), tab("c.glb")],
        used: ["a.glb", "c.glb", "b.glb"]
            .map(|path| Some(path.into()))
            .into(),
        chosen: Some("d.glb".into()),
        ..FolderState::default()
    };
    leave(&bench.home, &folder, &left);
    bench.open(&folder);
    reader.begins("b");
    // The list is whole while it is still read.
    assert_eq!(bench.names(), ["a", "b", "c", "d", "e"]);
    assert_eq!((bench.count(), bench.shown()), ("5".to_owned(), None));
    assert_eq!(bench.tabs().1, 2);
    assert!(bench.sees("coming"));
    reader.open("b", End::Give);
    reader.answers_and_settles(&mut bench);
    assert_eq!(bench.shown().as_deref(), Some("b"));
    assert!(reader.begun.try_recv().is_err());

    // The model of the library is read once it is seen, and it is the one that was chosen.
    assert_eq!(bench.chosen(), Some(folder.join("d.glb")));
    reader.open("d", End::Give);
    bench.press("ctrl-pageup");
    reader.begins("a");
    bench.press("ctrl-pageup");
    reader.begins("d");
    reader.open("a", End::Give);
    reader.answers_and_settles(&mut bench);
    assert_eq!(bench.shown().as_deref(), Some("d"));
    assert!(reader.begun.try_recv().is_err());
}

/// The library is shown: its model is the only one that is read, and not the first of the list.
#[gpui_kit::test]
fn the_chosen_model_comes_back(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    cx.update(|cx| gpui_design_system::init(Identity::new("Kassets"), cx));
    let (mut bench, reader) = next(home, cx);
    let folder = bench.folder("opened", &["a.glb", "b.glb", "c.glb"]);
    let left = FolderState {
        chosen: Some("c.glb".into()),
        library: Look {
            view: Some("top".into()),
            ..Look::default()
        },
        ..FolderState::default()
    };
    leave(&bench.home, &folder, &left);
    reader.open("c", End::Give);
    bench.open(&folder);
    reader.begins("c");
    reader.answers_and_settles(&mut bench);
    assert_eq!(bench.shown().as_deref(), Some("c"));
    assert_eq!(bench.named(), Some(View::Top));
    assert!(reader.begun.try_recv().is_err());

    // One that comes before it while the folder is open does not take its place.
    let before = bench.folder("opened", &["0.glb"]).join("0.glb");
    bench.changed(&came(&before));
    assert_eq!(bench.names(), ["0", "a", "b", "c"]);
    assert_eq!(bench.chosen(), Some(folder.join("c.glb")));
    fs::remove_file(before).unwrap();

    // It is gone since: the first one takes its place.
    let home = bench.close();
    fs::remove_file(folder.join("c.glb")).unwrap();
    let (mut bench, reader) = next(home, cx);
    reader.open("a", End::Give);
    bench.open(&folder);
    reader.begins("a");
    reader.answers_and_settles(&mut bench);
    assert_eq!(bench.chosen(), Some(folder.join("a.glb")));
    assert_eq!(bench.named(), Some(View::Top));
}

#[gpui_kit::test]
fn the_list_comes_back_to_its_place(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let names: Vec<_> = (0..80).map(|index| format!("m{index:02}.glb")).collect();
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    let folder = bench.folder("opened", &names);
    bench.open(&folder);
    assert_eq!(bench.first_name(), None);
    bench.wheel(30.0);
    let first = bench.first_name().expect("it is not at its top");
    // The chosen one is out of sight, and stays there.
    let chosen = bench.chosen();
    assert_eq!(chosen, Some(folder.join("m00.glb")));
    let home = bench.close();

    // Others came before it.
    for index in 0..7 {
        fs::write(folder.join(format!("a{index}.glb")), "not a model").unwrap();
    }
    let loader = Loader::new(Limits::default(), 1 << 30, || {}).unwrap();
    let mut bench = bench_at(home, loader, None, cx);
    bench.open(&folder);
    assert_eq!(bench.count(), "87");
    assert_eq!(bench.first_name(), Some(first.clone()));
    assert_eq!(bench.chosen(), chosen);

    // Behind the tab of a model too, whether the library is looked at or not.
    bench.press("enter");
    for _ in 0..2 {
        let home = bench.close();
        let loader = Loader::new(Limits::default(), 1 << 30, || {}).unwrap();
        bench = bench_at(home, loader, None, cx);
        bench.open(&folder);
        assert_eq!(bench.tabs().1, 1);
    }
    bench.press("ctrl-tab");
    assert_eq!(bench.first_name(), Some(first.clone()));

    // The model that was there is gone: the chosen one is what there is to see.
    let home = bench.close();
    fs::remove_file(folder.join(format!("{first}.glb"))).unwrap();
    let loader = Loader::new(Limits::default(), 1 << 30, || {}).unwrap();
    let mut bench = bench_at(home, loader, None, cx);
    bench.open(&folder);
    assert!(bench.sees(&format!("model-{}", chosen.unwrap().display())));
}

/// The user is there before the end of the list.
#[gpui_kit::test]
fn what_the_user_does_meanwhile_wins(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let left = FolderState {
        chosen: Some("m70.glb".into()),
        first: Some("m60.glb".into()),
        ..FolderState::default()
    };
    let names = |range: std::ops::Range<usize>| range.map(|index| format!("m{index:02}.glb"));
    for key in ["down", "ctrl-f"] {
        let folder = bench.folder("slow", &[]);
        let opened = Folder::open(&folder).unwrap();
        let (say, news) = async_channel::unbounded();
        let kept = Some(Box::new(left.clone()));
        say.try_send(News::Opened(opened, kept)).unwrap();
        say.try_send(News::Scripted(false)).unwrap();
        say.try_send(found(&folder, names(0..50))).unwrap();
        let path = folder.clone();
        let follow = |library: &mut Library, cx: &mut Context<Library>| {
            library.follow(path, news, cx);
        };
        bench.library.update(&mut bench.cx, follow);
        bench.settle();
        // Another one is not shown meanwhile.
        assert_eq!((bench.names().len(), bench.chosen()), (50, None));

        bench.press(key);
        if key == "ctrl-f" {
            bench.write("m0");
        }
        let chosen = bench.chosen();
        assert_eq!(chosen, Some(folder.join("m00.glb")), "{key}");
        say.try_send(found(&folder, names(50..80))).unwrap();
        drop(say);
        bench.settle();
        assert_eq!(bench.chosen(), chosen, "{key}");
        assert_eq!(bench.first_name(), None, "{key}");
    }
}

#[gpui_kit::test]
fn the_grid_comes_back_with_its_width_and_its_place(cx: &mut TestAppContext) {
    let (mut bench, _easel) = easel_bench(None, cx);
    let names: Vec<_> = (0..200).map(|index| format!("m{index:03}.glb")).collect();
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    let folder = bench.folder("opened", &names);
    let other = bench.folder("other", &["a.glb"]);
    let resize = |width| {
        move |library: &mut Library, cx: &mut Context<Library>| {
            library.widths.resize(width, true);
            cx.notify();
        }
    };
    bench.open(&folder);
    bench.library.update(&mut bench.cx, resize(350.0));
    bench.library.update(&mut bench.cx, resize(600.0));
    bench.settle();
    bench.press("end");
    bench.press("pageup");
    let first = bench.first_name();
    assert!(first.is_some());
    let chosen = bench.chosen();

    bench.open(&other);
    bench.library.update(&mut bench.cx, resize(250.0));
    bench.open(&folder);
    let widths = bench.read(|library| library.widths.kept());
    assert_eq!(widths, (350.0, Some(600.0), true));
    assert_eq!((bench.first_name(), bench.chosen()), (first, chosen));
    bench.open(&other);
    let widths = bench.read(|library| library.widths.kept());
    assert_eq!((widths.0, widths.2), (250.0, false));
}

#[gpui_kit::test]
fn nothing_is_written_while_something_moves(cx: &mut TestAppContext) {
    let (mut bench, _reader, folder) = chairs(&["a"], cx);
    bench.rest();
    let light = |bench: &Bench| bench.kept(&folder).unwrap().library.light;
    let before = light(&bench);
    let state = state_in(&bench.home).parent().unwrap().to_owned();
    let content = content(&state);
    for _ in 0..8 {
        bench.tap("l");
        bench.pass(300);
        assert_eq!(super::content(&state), content);
    }
    bench.rest();
    let (_, now) = bench.looks();
    assert_eq!(light(&bench), Some(now.yaw));
    assert_ne!(light(&bench), before);

    // Nor when nothing did.
    let content = super::content(&state);
    for _ in 0..8 {
        bench.pass(900);
    }
    assert_eq!(super::content(&state), content);
}

#[gpui_kit::test]
fn the_window_opens_as_large_as_it_was(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let folder = bench.folder("opened", &["a.glb"]);
    bench.cx.simulate_resize(size(px(900.0), px(520.0)));
    bench.rest();
    // Nothing is kept before a folder is opened.
    assert!(!state_in(&bench.home).exists());
    bench.open(&folder);
    bench.rest();
    let expected = WindowState {
        width: 900.0,
        height: 520.0,
        ..WindowState::default()
    };
    assert_eq!(bench.keeper.window(), expected);

    let mut opened = |kept| bench.cx.update(|_, cx| bounds(kept, cx));
    let WindowBounds::Windowed(there) = opened(expected) else {
        panic!("it does not take the whole screen");
    };
    assert_eq!(there.size, size(px(900.0), px(520.0)));
    let maximized = opened(WindowState {
        is_maximized: true,
        ..expected
    });
    // The size it goes back to.
    assert_eq!(maximized, WindowBounds::Maximized(there));
}

#[gpui_kit::test]
fn the_chosen_category_comes_back(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let sets = ["beds", "chairs", "lamps", "tables"];
    let names = sets.iter().flat_map(|set| {
        let names = (0..20).map(move |index| format!("{set}/{set}_{index:02}.glb"));
        names.collect::<Vec<_>>()
    });
    let names: Vec<_> = names.collect();
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    let folder = bench.folder("opened", &names);
    bench.open(&folder);
    // In `All`, the place is found again past the names of several categories.
    let first = "lamps_07";
    let library = bench.library.clone();
    library.update(&mut bench.cx, |library, cx| {
        let index = (0..80).find(|index| library.rows.get(*index).unwrap().name == first);
        let down = library.down_to(index.unwrap());
        library.list.scroll_to(down);
        cx.notify();
    });
    drop(library);
    bench.settle();
    assert_eq!(bench.first_name().as_deref(), Some(first));
    let again = |bench: Bench, cx: &mut TestAppContext| {
        let loader = Loader::new(Limits::default(), 1 << 30, || {}).unwrap();
        let mut bench = bench_at(bench.close(), loader, None, cx);
        bench.open(&folder);
        bench
    };
    let mut bench = again(bench, cx);
    assert_eq!(bench.first_name().as_deref(), Some(first));

    let chairs = bench.row("Chairs");
    bench.click(&chairs);
    let bench = again(bench, cx);
    assert_eq!(bench.chosen_category().as_deref(), Some("Chairs"));
    assert_eq!(bench.names().len(), 20);

    // It is gone since: every model is there.
    fs::remove_dir_all(folder.join("chairs")).unwrap();
    let mut bench = again(bench, cx);
    assert_eq!((bench.chosen_category(), bench.names().len()), (None, 60));
    bench.rest();
    assert_eq!(bench.kept(&folder).unwrap().category, None);
}
