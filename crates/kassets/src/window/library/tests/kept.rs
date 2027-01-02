//! What is tried on a model is never lost in silence: after a crash, when its tab is closed, when
//! its file is saved again, when a part is gone, and when the disk refuses.

use gpui_kit::{MouseDownEvent, MouseUpEvent, PlatformInput};
use kassets_core::changes::{
    Changes, LayerChange, Mask, Said, Setting, Settings, Share, Target, Tint,
};
use kassets_core::trials::Trials;

use super::again::{came, paint, saved};
use super::*;
use crate::window::library::kept::PATIENCE;
use crate::window::trials::{Change, Way};

/// The parts of the chair of the demo that are changed here.
pub(super) const SEAT: &str = "chair/frame/seat";
pub(super) const BACK: &str = "chair/frame/back";

/// What is on the disk for a model.
pub(super) fn on_disk(state: &TempDir, model: &Path) -> Changes {
    let folder = Folder::open(model.parent().unwrap()).unwrap();
    let trials = Trials::beside(&state_in(state));
    let model = fs::canonicalize(model).unwrap();
    trials.open(&folder, &model).unwrap().changes
}

pub(super) fn files(state: &TempDir) -> usize {
    let trials = state_in(state).with_file_name("trials");
    let entries = fs::read_dir(trials).into_iter().flatten();
    let names = entries.map(|entry| entry.unwrap().path());
    names.filter(|path| path.extension().is_some()).count()
}

/// The chair without its seat: a file of the same length, where it has another name.
fn without_the_seat(file: &Path) {
    let mut bytes = fs::read(demo().join("chair.glb")).unwrap();
    let (name, other) = (b"\"seat\"", b"\"sofa\"");
    let places = bytes.windows(name.len()).enumerate();
    let places = places.filter(|(_, at)| at == name).map(|(at, _)| at);
    let places: Vec<usize> = places.collect();
    assert!(!places.is_empty());
    for at in places {
        bytes[at..at + name.len()].copy_from_slice(other);
    }
    fs::write(file, bytes).unwrap();
}

impl Bench {
    /// A hand is done with the metal of a part of the model that is shown.
    pub(super) fn tries(&mut self, part: &str, share: f32) {
        let setting = Setting::Metallic(Said::To(Share::new(share).unwrap()));
        let target = Target::Object(part.to_owned());
        let change = |library: &mut Library, cx: &mut Context<Library>| {
            library.view.update(cx, |view, cx| {
                view.trials
                    .change(Change::Done(LayerChange::Setting(setting)), None, || {
                        vec![target]
                    });
                cx.notify();
            });
        };
        self.library.update(&mut self.cx, change);
        self.cx.run_until_parked();
    }

    /// What is tried on the model that is shown.
    pub(super) fn tried(&self) -> Changes {
        self.library.read_with(&self.cx, |library, cx| {
            library.view.read(cx).trials.changes()
        })
    }

    pub(super) fn waiting(&self) -> Vec<Target> {
        self.library.read_with(&self.cx, |library, cx| {
            library.view.read(cx).trials.waiting().to_vec()
        })
    }

    /// The toasts that are there: what they say.
    fn titles(&self) -> Vec<String> {
        self.library.read_with(&self.cx, |library, cx| {
            let toasts = library.toasts.read(cx);
            toasts.toasts().map(|it| it.title().to_owned()).collect()
        })
    }

    pub(super) fn is_dotted(&self, model: &Path) -> bool {
        let model = fs::canonicalize(model).unwrap();
        self.read(|library| library.kept.is_tried(&model))
    }

    pub(super) fn is_asked(&self) -> bool {
        self.read(|library| library.closing.is_asked())
    }

    fn undo(&mut self) -> bool {
        let undo = |library: &mut Library, cx: &mut Context<Library>| {
            library.view.update(cx, |view, cx| {
                cx.notify();
                view.trials.travel(Way::Undo).is_some()
            })
        };
        self.library.update(&mut self.cx, undo)
    }

    /// Another window on the same folder, whose state is the one of `home`.
    pub(super) fn starts(home: TempDir, folder: &Path, cx: &mut TestAppContext) -> Self {
        Self::starts_lit(home, folder, Shadows::COARSE, cx)
    }

    /// The same with this light.
    pub(super) fn starts_lit(
        home: TempDir,
        folder: &Path,
        shadows: Shadows,
        cx: &mut TestAppContext,
    ) -> Self {
        let loader = Loader::new(Limits::default(), 1 << 30, || {}).unwrap();
        let mut bench = bench_lit(home, loader, None, shadows, cx);
        bench.calm(true);
        bench.open(folder);
        bench.wait("the chair", |bench| bench.shown().is_some());
        bench.settle();
        bench
    }
}

/// A real chair, chosen in the library.
pub(super) fn chair(cx: &mut TestAppContext) -> (Bench, PathBuf) {
    cx.update(|cx| gpui_design_system::init(Identity::new("Kassets"), cx));
    let home = tempfile::tempdir().unwrap();
    let file = home.path().join("opened/chair.glb");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::copy(demo().join("chair.glb"), &file).unwrap();
    let bench = Bench::starts(home, file.parent().unwrap(), cx);
    (bench, file)
}

pub(super) fn copy_all(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let copy = to.join(path.file_name().unwrap());
        match path.is_dir() {
            true => copy_all(&path, &copy),
            false => drop(fs::copy(&path, &copy).unwrap()),
        }
    }
}

#[gpui_kit::test]
fn a_trial_is_there_after_a_crash(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    assert!(!bench.is_dotted(&file));
    assert_eq!((bench.tabs().0.len(), files(&bench.home)), (0, 0));
    bench.press("4");
    let looks = bench.looks();

    // The first change gives the model a tab, behind what is looked at.
    bench.tries(SEAT, 0.5);
    let tried = bench.tried();
    assert_eq!(bench.tabs(), (vec!["chair".to_owned()], 0));
    assert!(bench.is_dotted(&file) && bench.is_in_list());
    assert_eq!(bench.looks(), looks);
    // Those that come together are written together, and soon.
    bench.tries(BACK, 0.25);
    assert_eq!(files(&bench.home), 0);
    let both = bench.tried();
    assert_ne!(both, tried);
    bench.pass(250);
    assert_eq!(on_disk(&bench.home, &file), both);
    // Undoing is a change too.
    assert!(bench.undo());
    bench.rest();
    assert_eq!(on_disk(&bench.home, &file), tried);

    // The process is killed there: this is all that is left of it.
    let left = tempfile::tempdir().unwrap();
    copy_all(&bench.home.path().join("state"), &left.path().join("state"));
    let _models = bench.close();

    let mut bench = Bench::starts(left, file.parent().unwrap(), cx);
    assert_eq!(bench.tried(), tried);
    assert!(bench.is_dotted(&file));
    assert_eq!(bench.tabs(), (vec!["chair".to_owned()], 0));
    // There is no history on the disk.
    assert!(!bench.undo());
    assert!(bench.titles().is_empty());

    // As it was opened, there is nothing to keep.
    let all = |library: &mut Library, cx: &mut Context<Library>| {
        library.view.update(cx, |view, cx| {
            view.trials.all_as_kept();
            cx.notify();
        });
    };
    bench.library.update(&mut bench.cx, all);
    bench.pass(250);
    assert!(!bench.is_dotted(&file));
    assert_eq!(files(&bench.home), 0);
}

#[gpui_kit::test]
fn the_layers_of_a_trial_are_there_at_the_next_start(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    for key in ["p", "down", "down"] {
        bench.press(key);
    }
    let lay = |library: &mut Library, cx: &mut Context<Library>| {
        library.view.update(cx, |view, cx| {
            let (targets, pieces) = (view.parts.targets(), view.parts.pieces());
            let trials = &mut view.trials;
            let low = trials.add_layer(&targets, &pieces).unwrap();
            let high = trials.add_layer(&targets, &pieces).unwrap();
            trials.rename_layer(low, "Under \"all\"");
            let tint = Setting::Tint(Said::To(Tint([200, 180, 150])));
            for change in [
                LayerChange::Setting(tint),
                LayerChange::Strength(Share::new(0.42).unwrap()),
                LayerChange::Mask(Mask::Edges),
            ] {
                trials.change(Change::Done(change), Some(low), || targets.clone());
            }
            trials.hide_layer(&targets, high, true);
            // The first one is over the other now.
            trials.move_layer(&targets, high, Some(low));
            trials.move_layer(&targets, low, Some(high));
            cx.notify();
        });
    };
    bench.library.update(&mut bench.cx, lay);
    bench.pass(250);
    let tried = bench.tried();
    assert_eq!(on_disk(&bench.home, &file), tried);

    let home = bench.close();
    let bench = Bench::starts(home, file.parent().unwrap(), cx);
    assert_eq!(bench.tried(), tried);
    let (_, layers) = tried.layered().next().unwrap();
    let [low, high] = &layers.list[..] else {
        panic!("{layers:?}");
    };
    assert_eq!((&*low.name, low.settings.hidden), ("Layer 2", true));
    assert_eq!(
        (&*high.name, high.settings.hidden),
        ("Under \"all\"", false)
    );
    let strength = Share::new(0.42).unwrap();
    assert_eq!((high.strength, high.mask), (strength, Mask::Edges));
    let tint = Some(Said::To(Tint([200, 180, 150])));
    assert_eq!(high.settings.tint, tint);
}

#[gpui_kit::test]
fn a_click_shorter_than_an_image_is_kept(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    // The whole look of a part is in sight from 700 high; lower, it scrolls under the list.
    bench.resize(1000.0, 700.0);
    for key in ["p", "down", "down"] {
        bench.press(key);
    }
    let press = |window: &mut Window, cx: &mut App| {
        let position = window.find("part-metal-track").bounds().center();
        let (button, click_count) = (MouseButton::Left, 1);
        let pressed = MouseDownEvent {
            button,
            position,
            click_count,
            ..MouseDownEvent::default()
        };
        let released = MouseUpEvent {
            button,
            position,
            click_count,
            ..MouseUpEvent::default()
        };
        window.dispatch_event(PlatformInput::MouseDown(pressed), cx);
        window.dispatch_event(PlatformInput::MouseUp(released), cx);
    };
    bench.cx.update(press);
    bench.pass(250);
    let tried = bench.tried();
    assert!(!tried.is_empty());
    assert_eq!(on_disk(&bench.home, &file), tried);
    // The control only learns now that it was let go.
    let corner = point(px(2.0), px(2.0));
    bench
        .cx
        .simulate_mouse_move(corner, None, Modifiers::none());
    bench.pass(250);
    assert_eq!(bench.tried(), tried);
    assert_eq!(on_disk(&bench.home, &file), tried);
}

/// The page of the textures, for the whole chair.
pub(super) fn on_the_textures(bench: &mut Bench) {
    for key in ["p", "down", "t"] {
        bench.press(key);
    }
}

pub(super) fn dressed(bench: &mut Bench) {
    bench.wait("the texture", |bench| {
        bench.library.read_with(&bench.cx, |library, cx| {
            !library.view.read(cx).card().unwrap().is_waiting()
        })
    });
    bench.settle();
}

#[gpui_kit::test]
fn a_texture_that_is_only_pointed_at_is_no_trial(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    let red = file.with_file_name("red.png");
    paint(&red, [200, 30, 30]);
    bench.changed(&came(&red));
    bench.settle();
    on_the_textures(&mut bench);
    let point_at = |bench: &mut Bench, id: &'static str| {
        bench.cx.update(|window, cx| window.hover(id, cx));
        bench.settle();
        dressed(bench);
    };
    let nothing = |bench: &Bench| {
        assert!(!bench.is_dotted(&file) && bench.tabs().0.is_empty());
        assert_eq!(files(&bench.home), 0);
    };
    point_at(&mut bench, "texture-red.png");
    assert!(!bench.tried().is_empty(), "it is not worn");
    nothing(&bench);
    point_at(&mut bench, "textures-back");
    assert!(bench.tried().is_empty());
    nothing(&bench);

    // What was changed before is all that is kept.
    bench.tries(SEAT, 0.5);
    let tried = bench.tried();
    point_at(&mut bench, "texture-red.png");
    assert_ne!(bench.tried(), tried);
    assert_eq!(on_disk(&bench.home, &file), tried);
    let home = bench.close();
    assert_eq!(on_disk(&home, &file), tried);
}

#[gpui_kit::test]
fn a_texture_from_elsewhere_comes_back(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    let away = tempfile::tempdir().unwrap();
    let blue = fs::canonicalize(away.path()).unwrap().join("blue.png");
    paint(&blue, [30, 30, 200]);
    on_the_textures(&mut bench);
    let take = |library: &mut Library, cx: &mut Context<Library>| {
        let blue = blue.clone();
        library
            .view
            .update(cx, |view, cx| view.take_elsewhere(blue, cx));
    };
    bench.library.update(&mut bench.cx, take);
    bench.settle();
    dressed(&mut bench);
    let tried = bench.tried();
    assert!(bench.is_dotted(&file));
    // By its whole path.
    let kept = on_disk(&bench.home, &file);
    assert_eq!(kept, tried);
    let worn = kept.iter().filter_map(|(_, is)| is.texture.clone());
    let worn: Vec<_> = worn.filter_map(Said::value).collect();
    assert!(!worn.is_empty());
    for file in worn.iter().flat_map(|worn| worn.files().values()) {
        assert!(file.is_elsewhere());
        assert_eq!(Path::new(file.path()), blue);
    }

    let home = bench.close();
    let mut bench = Bench::starts(home, file.parent().unwrap(), cx);
    assert_eq!(bench.tried(), tried);
    dressed(&mut bench);
    // It is found, and worn: nothing is said of it.
    assert!(bench.titles().is_empty());
}

#[gpui_kit::test]
fn what_the_end_of_the_window_leaves_is_written(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    bench.tries(SEAT, 0.5);
    let tried = bench.tried();
    assert_eq!(files(&bench.home), 0);
    // Nothing is asked.
    let home = bench.close();
    assert_eq!(on_disk(&home, &file), tried);
}

#[gpui_kit::test]
fn a_trial_comes_back_with_its_folder(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    bench.tries(SEAT, 0.5);
    let tried = bench.tried();
    let other = bench.folder("other", &[]);
    bench.open(&other);
    assert!(bench.tabs().0.is_empty());
    bench.open(file.parent().unwrap());
    bench.wait("the chair", |bench| bench.shown().is_some());
    assert_eq!(bench.tried(), tried);
    assert!(bench.is_dotted(&file));
}

#[gpui_kit::test]
fn a_trial_that_does_not_come_does_not_hold_its_model(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    bench.tries(SEAT, 0.5);
    let tried = bench.tried();
    let home = bench.close();

    let loader = Loader::new(Limits::default(), 1 << 30, || {}).unwrap();
    let mut bench = bench_at(home, loader, None, cx);
    bench.calm(true);
    let (answer, stuck) = async_channel::bounded(1);
    bench
        .library
        .update(&mut bench.cx, |library, _| library.kept.stuck = Some(stuck));
    let folder = file.parent().unwrap().to_owned();
    bench
        .library
        .update(&mut bench.cx, |library, cx| library.open(folder, cx));
    bench.pass(100);
    // The model is read, and waits for its trial.
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(2) {
        thread::sleep(Duration::from_millis(50));
        bench.library.update(&mut bench.cx, Library::woken);
        bench.cx.run_until_parked();
    }
    assert_eq!(bench.shown(), None);
    bench.pass(PATIENCE.as_millis() as u64);
    bench.wait("the chair", |bench| bench.shown().is_some());
    assert!(bench.tried().is_empty());
    // It comes after all.
    drop(answer);
    bench.settle();
    assert_eq!(bench.tried(), tried);
}

#[gpui_kit::test]
fn closing_a_tab_with_a_trial_asks(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    // Without a trial, nothing is asked.
    bench.press("enter");
    assert_eq!(bench.tabs().1, 1);
    bench.press("ctrl-w");
    assert!(!bench.is_asked() && bench.tabs().0.is_empty());

    bench.press("enter");
    bench.tries(SEAT, 0.5);
    let tried = bench.tried();
    bench.press("ctrl-w");
    assert!(bench.is_asked() && bench.sees("leave-action"));
    assert_eq!(bench.tabs().1, 1);
    // With what would be lost.
    let is_drawn = |bench: &Bench| {
        bench.read(|library| {
            let picture = library.closing.picture();
            picture.is_some_and(|picture| picture.size(0).width.0 == 640)
        })
    };
    bench.wait("the picture", is_drawn);
    bench.settle();
    assert!(bench.sees("leave-picture-as-opened"));
    // The keys of the window are not for what is behind.
    let looks = bench.looks();
    for key in ["ctrl-w", "ctrl-tab", "ctrl-z", "4"] {
        bench.press(key);
    }
    assert_eq!((bench.tabs().1, bench.tried()), (1, tried.clone()));
    assert_eq!(bench.looks(), looks);
    bench.press("escape");
    assert!(!bench.is_asked() && !bench.sees("leave-action"));
    assert_eq!(bench.tabs().1, 1);

    // Left as it is: the model keeps its trial, and loses its tab.
    bench.press("ctrl-w");
    bench.click("leave-stay");
    assert!(!bench.is_asked() && bench.tabs().0.is_empty());
    assert!(bench.is_dotted(&file));
    assert_eq!(bench.tried(), tried);
    assert_eq!(on_disk(&bench.home, &file), tried);

    // The middle button takes the same way.
    bench.press("enter");
    let id = bench.read(|library| library.tabs.shown().0);
    let at = bench.on_tab(&format!("tabs-{id}"));
    let none = Modifiers::none();
    bench.cx.simulate_mouse_down(at, MouseButton::Middle, none);
    bench.cx.simulate_mouse_up(at, MouseButton::Middle, none);
    bench.settle();
    assert!(bench.is_asked());
    bench.click("leave-danger");
    assert!(!bench.is_asked() && bench.tabs().0.is_empty());
    assert!(bench.tried().is_empty() && !bench.is_dotted(&file));
    bench.pass(250);
    assert_eq!(files(&bench.home), 0);
}

#[gpui_kit::test]
fn the_question_keeps_the_keyboard_when_the_window_changes_size(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    bench.press("enter");
    bench.tries(SEAT, 0.5);
    bench.press("ctrl-w");
    bench.wait("the picture", |bench| {
        bench.read(|library| library.closing.picture().is_some())
    });
    for (width, height) in [(1100.0, 700.0), (1280.0, 800.0)] {
        bench.cx.simulate_resize(size(px(width), px(height)));
        bench.settle();
        assert!(bench.is_asked() && bench.sees("leave-action"));
    }
    bench.write("Red");
    bench.press("enter");
    assert!(!bench.is_asked() && bench.tabs().0.is_empty());
    assert!(!bench.is_dotted(&file));
}

#[gpui_kit::test]
fn a_file_saved_again_takes_its_trial_back(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    bench.tries(BACK, 0.5);
    let (tried, first) = (bench.tried(), bench.reading());
    without_the_seat(&file);
    bench.changed(&saved(&file));
    bench.wait_for_another(first);
    assert_eq!(bench.tried(), tried);
    assert!(bench.waiting().is_empty() && !bench.sees("waits"));
    // It goes on from there.
    assert!(bench.undo());
    assert!(bench.tried().is_empty());
}

#[gpui_kit::test]
fn the_changes_of_a_part_that_is_gone_wait(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    bench.tries(SEAT, 0.5);
    bench.tries(BACK, 0.5);
    let (tried, first) = (bench.tried(), bench.reading());
    assert!(!bench.sees("waits"));
    without_the_seat(&file);
    bench.changed(&saved(&file));
    bench.wait_for_another(first);
    assert_eq!(bench.waiting(), [Target::Object(SEAT.to_owned())]);
    // Said over the picture, folded, and not by a toast.
    assert!(bench.sees("waits") && bench.titles().is_empty());
    assert_eq!(bench.tried(), tried);
    // They stay on the disk through another change.
    bench.tries(BACK, 0.25);
    bench.pass(250);
    let seat = Target::Object(SEAT.to_owned());
    let metal = on_disk(&bench.home, &file).get(&seat).metallic;
    assert!(metal.is_some());

    // The part comes back, and so do they.
    let second = bench.reading();
    fs::copy(demo().join("chair.glb"), &file).unwrap();
    bench.changed(&saved(&file));
    bench.wait_for_another(second);
    assert!(bench.waiting().is_empty() && !bench.sees("waits"));
    assert_eq!(bench.tried().get(&seat).metallic, metal);
}

#[gpui_kit::test]
fn a_full_disk_is_said_and_stops_nothing(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    // Nothing can be written in the place of the trials.
    let trials = state_in(&bench.home).with_file_name("trials");
    fs::create_dir_all(trials.parent().unwrap()).unwrap();
    fs::write(&trials, "in the way").unwrap();
    for share in [0.25, 0.5, 0.75] {
        bench.tries(SEAT, share);
        bench.pass(250);
    }
    // Once, whatever the number of changes.
    assert_eq!(bench.titles(), ["What is tried on chair is not written"]);
    let tried = bench.tried();
    // Its tab can be closed: it goes on in the window.
    bench.press("enter");
    bench.press("ctrl-w");
    bench.click("leave-stay");
    assert!(bench.tabs().0.is_empty());
    assert_eq!(bench.tried(), tried);

    // The next change writes all of it.
    fs::remove_file(&trials).unwrap();
    bench.tries(BACK, 0.5);
    bench.pass(250);
    bench.settle();
    assert_eq!(on_disk(&bench.home, &file), bench.tried());
    // What is left is about the tab.
    assert_eq!(bench.titles(), ["chair closed"]);
}

#[gpui_kit::test]
fn two_windows_do_not_cover_each_other(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    let folder = Folder::open(file.parent().unwrap()).unwrap();
    let model = fs::canonicalize(&file).unwrap();
    // Another window writes, while this one has read nothing of it.
    let other = |share: f32| {
        let trials = Trials::beside(&state_in(&bench.home));
        let opened = trials.open(&folder, &model).unwrap();
        let settings = Settings {
            roughness: Some(Said::To(Share::new(share).unwrap())),
            ..Settings::default()
        };
        let mut changes = opened.changes;
        changes.put(Target::Object(BACK.to_owned()), settings);
        opened.file.give(changes.clone());
        opened.file.write().unwrap();
        changes
    };
    let theirs = other(0.5);
    bench.tries(SEAT, 0.5);
    bench.pass(250);
    bench.tries(SEAT, 0.25);
    bench.pass(250);
    bench.settle();
    assert_eq!(bench.titles(), ["Something else has changed chair too"]);
    assert_eq!(on_disk(&bench.home, &file), theirs);
    // Theirs is taken.
    bench.click("toast-1-action-2");
    assert_eq!(bench.tried(), theirs);
    assert!(bench.titles().is_empty());

    // Then the one of this window is kept.
    let other = Trials::beside(&state_in(&bench.home));
    let opened = other.open(&folder, &model).unwrap();
    opened.file.give(Changes::default());
    opened.file.write().unwrap();
    bench.tries(SEAT, 0.75);
    bench.pass(250);
    bench.settle();
    assert_eq!(files(&bench.home), 0);
    bench.click("toast-2-action");
    assert_eq!(on_disk(&bench.home, &file), bench.tried());
    assert!(bench.titles().is_empty());
}

#[gpui_kit::test]
fn the_window_says_that_something_else_ended_the_trial(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    bench.tries(SEAT, 0.5);
    bench.pass(250);
    bench.settle();
    assert_eq!(on_disk(&bench.home, &file), bench.tried());
    // `ka variants reset` gives it up, as a command does: the model as opened is on the disk.
    let folder = Folder::open(file.parent().unwrap()).unwrap();
    let model = fs::canonicalize(&file).unwrap();
    let trials = Trials::beside(&state_in(&bench.home));
    let opened = trials.open(&folder, &model).unwrap();
    opened.file.give(Changes::default());
    opened.file.write().unwrap();
    bench.tries(SEAT, 0.25);
    bench.pass(250);
    bench.settle();
    assert_eq!(bench.titles(), ["Something else has changed chair too"]);
    assert_eq!(on_disk(&bench.home, &file), Changes::default());
}

#[gpui_kit::test]
fn a_file_corrected_by_hand_says_what_is_wrong(cx: &mut TestAppContext) {
    let (mut bench, file) = chair(cx);
    bench.tries(SEAT, 0.5);
    let tried = bench.tried();
    let home = bench.close();
    let trials = state_in(&home).with_file_name("trials");
    let find = || {
        let paths = fs::read_dir(&trials).unwrap().map(|it| it.unwrap().path());
        let mut paths = paths.filter(|path| path.extension().is_some_and(|it| it == "toml"));
        paths.next().unwrap()
    };
    let text = fs::read_to_string(find()).unwrap();
    fs::write(find(), format!("{text}\n[[change]]\nroughness = 2.0\n")).unwrap();
    let bench = Bench::starts(home, file.parent().unwrap(), cx);
    assert_eq!(bench.tried(), tried);
    assert_eq!(bench.titles(), ["1 change of chair is not understood"]);
    let home = bench.close();

    // One that is not a text of Kassets at all is put aside.
    fs::write(find(), "not = [a trial").unwrap();
    let bench = Bench::starts(home, file.parent().unwrap(), cx);
    assert!(bench.tried().is_empty());
    assert_eq!(bench.titles(), ["What was tried on chair cannot be read"]);
}
