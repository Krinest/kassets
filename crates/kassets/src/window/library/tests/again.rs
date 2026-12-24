//! What changes on the disk is said by the test, as the watch would, but for the last one. The time
//! is the one of the window.

use kassets_core::watch::{Changes, Unwatched};

use super::super::again::PATIENCE;
use super::*;
use crate::window::tests::difference;

pub(super) fn saved(path: &Path) -> Changes {
    Changes {
        changed: [path.to_owned()].into(),
        ..Changes::default()
    }
}

pub(super) fn came(path: &Path) -> Changes {
    Changes {
        added: [path.to_owned()].into(),
        ..Changes::default()
    }
}

pub(super) fn left(path: &Path) -> Changes {
    Changes {
        removed: [path.to_owned()].into(),
        ..Changes::default()
    }
}

impl Bench {
    /// The watch says this.
    pub(super) fn changed(&mut self, changes: &Changes) {
        self.library
            .update(&mut self.cx, |library, cx| library.changed(changes, cx));
        self.cx.run_until_parked();
    }

    /// The number of what is in the picture: another one for each reading.
    pub(super) fn reading(&self) -> Option<u64> {
        self.library.read_with(&self.cx, |library, cx| {
            library.view.read(cx).shown().map(Model::id)
        })
    }

    pub(super) fn is_gone(&self) -> bool {
        self.library
            .read_with(&self.cx, |library, cx| library.view.read(cx).is_gone())
    }

    pub(super) fn holds_an_error(&self) -> bool {
        self.read(|library| library.again.held.is_some())
    }

    /// Waits for a picture of another reading. Nothing else is seen meanwhile.
    pub(super) fn wait_for_another(&mut self, than: Option<u64>) {
        self.wait("another reading", |bench| {
            assert!(bench.shown().is_some() && bench.told().is_none());
            bench.reading() != than
        });
        assert!(!self.sees("coming"));
        self.settle();
    }
}

/// A folder with a model of the demo, which is in the picture, read for real.
fn shown(cx: &mut TestAppContext) -> (Bench, PathBuf) {
    let mut bench = bench(cx);
    bench.calm(true);
    let file = bench.folder("opened", &[]).join("a.glb");
    fs::copy(demo().join("chair_simple.glb"), &file).unwrap();
    bench.open(file.parent().unwrap());
    bench.wait("the picture", |bench| bench.draws() > 0);
    bench.settle();
    (bench, file)
}

/// A picture of one colour.
pub(super) fn paint(path: &Path, color: [u8; 3]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut picture = png::Encoder::new(fs::File::create(path).unwrap(), 1, 1);
    picture.set_color(png::ColorType::Rgb);
    let mut picture = picture.write_header().unwrap();
    picture.write_image_data(&color).unwrap();
}

#[gpui_kit::test]
fn a_model_saved_again_is_shown_again(cx: &mut TestAppContext) {
    let (mut bench, file) = shown(cx);
    bench.draw_whole();
    // Held by the hand, with another light.
    for key in ["4", "right", "+", "l"] {
        bench.press(key);
    }
    let (looks, first, picture) = (bench.looks(), bench.reading(), bench.screen.picture());

    fs::copy(demo().join("chair.glb"), &file).unwrap();
    bench.changed(&saved(&file));
    bench.pass(1_000);
    assert!(!bench.sees("coming"), "it blinks");
    bench.wait_for_another(first);
    assert_eq!(bench.looks(), looks);
    assert!(difference(&picture, &bench.screen.picture()) > 0.0);
    // The one before has left the card: it would never be shown again.
    let seen = bench.library.read_with(&bench.cx, |library, cx| {
        library.view.read(cx).card().unwrap().seen()
    });
    assert_eq!(seen, (0, 0));

    // A view that is chosen stays chosen.
    bench.press("4");
    let second = bench.reading();
    fs::copy(demo().join("chair_simple.glb"), &file).unwrap();
    bench.changed(&saved(&file));
    bench.wait_for_another(second);
    assert_eq!(bench.named(), Some(View::Back));
    assert_eq!(bench.looks().1, looks.1);

    // A change of something else is not one of the model.
    let (third, draws) = (bench.reading(), bench.draws());
    let other = file.with_file_name("b.glb");
    fs::write(&other, "not a model").unwrap();
    bench.changed(&came(&other));
    bench.wait("an answer", |bench| {
        bench.read(|library| library.again.asked.is_none())
    });
    bench.settle();
    assert_eq!((bench.reading(), bench.draws()), (third, draws));
}

#[gpui_kit::test]
fn a_texture_saved_again_is_shown_again(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.draw_whole();
    bench.calm(true);
    let folder = plate(&bench);
    bench.open(&folder);
    bench.wait("the picture", |bench| bench.draws() > 0);
    bench.settle();
    assert_eq!(bench.mark("plate"), Some(Mark::Incomplete));
    let looks = bench.looks();
    let mut before = (bench.reading(), bench.screen.picture());

    // Found by its name, where the model says, then saved again there.
    let (found, named) = (folder.join("else/paint.png"), folder.join("maps/paint.png"));
    for (path, color, changes) in [
        (&found, [250, 20, 20], came(&found)),
        (&named, [20, 250, 20], came(&named)),
        (&named, [20, 20, 250], saved(&named)),
    ] {
        paint(path, color);
        bench.changed(&changes);
        bench.wait_for_another(before.0);
        let after = (bench.reading(), bench.screen.picture());
        let changed = difference(&before.1, &after.1);
        assert!(changed > 0.05, "{color:?}: {changed} of the picture");
        assert_eq!(bench.looks(), looks);
        assert_eq!(bench.mark("plate"), None);
        before = after;
    }

    // Both are gone.
    fs::remove_file(&found).unwrap();
    fs::remove_file(&named).unwrap();
    bench.changed(&left(&named));
    bench.wait_for_another(before.0);
    assert_eq!(bench.mark("plate"), Some(Mark::Incomplete));
}

#[gpui_kit::test]
fn a_file_half_written_is_not_an_error(cx: &mut TestAppContext) {
    let (mut bench, reader, folder) = chairs(&["a"], cx);
    let file = folder.join("a.glb");
    let first = bench.reading();
    let is_as_it_was = |bench: &mut Bench| {
        assert_eq!(bench.reading(), first);
        assert_eq!((bench.told(), bench.mark("a")), (None, None));
        assert!(!bench.sees("coming") && !bench.is_gone());
    };

    // The tool stopped long enough for the watch to say it.
    reader.open("a", End::Fail(ReadErrorKind::Damaged));
    fs::write(&file, "half").unwrap();
    bench.changed(&saved(&file));
    reader.begins("a");
    reader.answers_and_settles(&mut bench);
    is_as_it_was(&mut bench);
    bench.pass(3_000);
    is_as_it_was(&mut bench);

    // The rest is there, and is still being read when the error has waited enough.
    reader.shut("a");
    fs::write(&file, "half and the other half").unwrap();
    bench.changed(&saved(&file));
    reader.begins("a");
    bench.pass(PATIENCE.as_millis() as u64);
    is_as_it_was(&mut bench);
    reader.open("a", End::Give);
    reader.answers_and_settles(&mut bench);
    let second = bench.reading();
    assert_ne!(second, first);
    bench.pass(2 * PATIENCE.as_millis() as u64);
    assert_eq!((bench.told(), bench.mark("a")), (None, None));

    // Broken for good, however many times it is written.
    reader.open("a", End::Fail(ReadErrorKind::Damaged));
    for (text, is_told) in [("bad", false), ("worse", false), ("the worst", true)] {
        fs::write(&file, text).unwrap();
        bench.changed(&saved(&file));
        reader.begins("a");
        reader.answers(&mut bench);
        assert_eq!(bench.reading(), second);
        bench.pass(PATIENCE.as_millis() as u64 / 3 + 1);
        assert_eq!(bench.told().is_some(), is_told, "{text}");
    }
    assert_eq!(bench.mark("a"), Some(Mark::Unreadable));

    // Another file changes: this one is not read again. Then it is right again.
    bench.changed(&saved(&folder.join("b.glb")));
    reader.answers_and_settles(&mut bench);
    assert!(reader.begun.try_recv().is_err() && !bench.holds_an_error());
    reader.open("a", End::Give);
    fs::write(&file, "right").unwrap();
    bench.changed(&saved(&file));
    reader.begins("a");
    reader.answers_and_settles(&mut bench);
    assert_eq!(bench.shown().as_deref(), Some("a"));
    assert_eq!((bench.told(), bench.mark("a")), (None, None));
}

#[gpui_kit::test]
fn a_file_that_disappears_is_told_and_its_picture_stays(cx: &mut TestAppContext) {
    let (mut bench, file) = shown(cx);
    bench.press("right");
    let (looks, first) = (bench.looks(), bench.reading());
    fs::remove_file(&file).unwrap();
    bench.changed(&left(&file));
    bench.wait("the error", Bench::holds_an_error);
    // It may be on its way back.
    assert!(!bench.sees("gone"));
    bench.pass(PATIENCE.as_millis() as u64);
    bench.settle();
    assert!(bench.sees("gone") && bench.is_gone());
    assert_eq!((bench.reading(), bench.told()), (first, None));
    assert_eq!(bench.mark("a"), Some(Mark::Unreadable));
    // The picture can still be turned.
    let draws = bench.draws();
    bench.press("left");
    assert!(bench.draws() > draws);
    bench.press("right");

    fs::copy(demo().join("chair_simple.glb"), &file).unwrap();
    bench.changed(&came(&file));
    bench.wait("the model", |bench| !bench.is_gone());
    bench.settle();
    assert!(!bench.sees("gone"));
    let turned = bench.looks().0.yaw - looks.0.yaw;
    assert!(turned.abs() < 1e-3, "{turned}");
    assert_eq!((bench.told(), bench.mark("a")), (None, None));
}

#[gpui_kit::test]
fn a_model_changed_behind_another_tab_is_new_when_it_is_seen(cx: &mut TestAppContext) {
    let (mut bench, reader, folder) = chairs(&["a", "b"], cx);
    bench.press("enter");
    for key in ["2", "left", "l"] {
        bench.press(key);
    }
    let (looks, first) = (bench.looks(), bench.reading());
    reader.press(&mut bench, "ctrl-tab");
    reader.press(&mut bench, "down");
    reader.begins("b");

    let file = folder.join("a.glb");
    fs::write(&file, "another chair").unwrap();
    bench.changed(&saved(&file));
    reader.answers_and_settles(&mut bench);
    // It is not read as long as nobody looks at it.
    assert!(reader.begun.try_recv().is_err());
    assert_eq!(bench.shown().as_deref(), Some("b"));

    bench.click_tab("tabs-1");
    reader.begins("a");
    reader.answers_and_settles(&mut bench);
    assert_eq!(bench.shown().as_deref(), Some("a"));
    assert_ne!(bench.reading(), first);
    assert_eq!(bench.looks(), looks);
}

#[gpui_kit::test]
fn many_saves_make_one_reading(cx: &mut TestAppContext) {
    let (mut bench, reader, folder) = chairs(&["a"], cx);
    let file = folder.join("a.glb");
    reader.shut("a");
    fs::write(&file, "saved").unwrap();
    bench.changed(&saved(&file));
    reader.begins("a");
    // While it is read.
    for time in 0..20 {
        fs::write(&file, format!("saved again {time}")).unwrap();
        bench.changed(&saved(&file));
    }
    assert!(reader.begun.try_recv().is_err());
    reader.open("a", End::Give);
    // The one that was begun, and one for all the others.
    reader.answers_and_settles(&mut bench);
    reader.begins("a");
    reader.answers_and_settles(&mut bench);

    // Nothing is new in what is told once more.
    let last = bench.reading();
    for _ in 0..20 {
        bench.changed(&saved(&file));
        reader.answers_and_settles(&mut bench);
    }
    assert!(reader.begun.try_recv().is_err() && reader.woken.try_recv().is_err());
    assert_eq!(bench.reading(), last);
}

#[gpui_kit::test]
fn nothing_is_asked_of_the_disk_at_rest(cx: &mut TestAppContext) {
    let (mut bench, reader, folder) = chairs(&["a"], cx);
    bench.changed(&Changes {
        began: true,
        ..Changes::default()
    });
    reader.answers_and_settles(&mut bench);
    // The disk is only asked through the loader, which would answer.
    fs::write(folder.join("a.glb"), "nobody told of it").unwrap();
    for _ in 0..10 {
        bench.pass(60_000);
    }
    assert!(bench.read(|library| library.again.asked.is_none()));
    assert!(reader.begun.try_recv().is_err() && reader.woken.try_recv().is_err());
    let frames = bench.cx.update(|window, cx| window.simulate_next_frame(cx));
    assert_eq!(frames, 0);
}

#[gpui_kit::test]
fn a_folder_that_is_not_watched_is_looked_at_when_the_window_comes_back(cx: &mut TestAppContext) {
    let (mut bench, reader, folder) = chairs(&["a"], cx);
    let first = bench.reading();
    bench.changed(&Changes {
        began: true,
        unwatched: Some(Unwatched::Network),
        ..Changes::default()
    });
    reader.answers_and_settles(&mut bench);
    fs::write(folder.join("a.glb"), "saved elsewhere").unwrap();
    bench.cx.deactivate_window();
    bench.settle();
    assert!(reader.woken.try_recv().is_err());

    bench.cx.update(|window, _| window.activate_window());
    bench.cx.run_until_parked();
    reader.begins("a");
    reader.answers_and_settles(&mut bench);
    assert_ne!(bench.reading(), first);
}

#[gpui_kit::test]
fn the_folder_before_is_not_watched_any_more(cx: &mut TestAppContext) {
    let (mut bench, reader, folder) = chairs(&["a"], cx);
    let (ended, ends) = mpsc::channel::<()>();
    let ended = Mutex::new(ended);
    // What wakes is dropped with the last thread that watches.
    bench.library.update(&mut bench.cx, |library, _| {
        library.watch(move || drop(ended.lock()));
    });
    let other = bench.folder("other", &["a.glb"]);
    bench.open(&other);
    reader.answers_and_settles(&mut bench);
    bench
        .library
        .update(&mut bench.cx, |library, _| library.watch(|| {}));
    bench.open(&folder);
    reader.answers_and_settles(&mut bench);
    let end = ends.recv_timeout(TOO_LONG);
    assert_eq!(end, Err(mpsc::RecvTimeoutError::Disconnected));
}

/// From the disk to the picture: the watch is a real one.
#[gpui_kit::test]
fn a_file_saved_by_another_tool_is_seen(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.calm(true);
    bench
        .library
        .update(&mut bench.cx, |library, _| library.watch(|| {}));
    let folder = plate(&bench);
    bench.open(&folder);
    bench.wait("the picture", |bench| bench.draws() > 0);
    // The watch may not have begun: what changes before it does is seen too.
    let picture = folder.join("maps/paint.png");
    paint(&picture, [250, 20, 20]);
    bench.wait("its texture", |bench| bench.mark("plate").is_none());

    // Written beside, then renamed.
    let first = bench.reading();
    let beside = folder.join("maps/paint.tmp");
    paint(&beside, [20, 20, 250]);
    fs::rename(&beside, &picture).unwrap();
    bench.wait_for_another(first);
}

#[gpui_kit::test]
fn a_texture_that_is_worn_is_followed_on_the_disk(cx: &mut TestAppContext) {
    let (mut bench, file) = shown(cx);
    let red = file.with_file_name("red.png");
    let tiles = |bench: &Bench| {
        bench.library.read_with(&bench.cx, |library, cx| {
            library.view.read(cx).texture_tiles_there()
        })
    };
    let is_read = |bench: &Bench| {
        bench.library.read_with(&bench.cx, |library, cx| {
            !library.view.read(cx).card().unwrap().is_waiting()
        })
    };
    // The whole model, then its textures: there is none yet.
    for key in ["p", "down", "t"] {
        bench.press(key);
    }
    assert_eq!(tiles(&bench), ["texture-as-opened"]);
    assert!(bench.sees("no-texture"));
    paint(&red, [200, 30, 30]);
    bench.changed(&came(&red));
    bench.settle();
    assert_eq!(tiles(&bench), ["texture-as-opened", "texture-red.png"]);

    bench.click("texture-red.png");
    bench.wait("the texture", is_read);
    bench.settle();
    let before = bench.screen.picture();
    paint(&red, [30, 30, 200]);
    bench.changed(&saved(&red));
    bench.settle();
    bench.wait("the texture again", is_read);
    bench.settle();
    assert!(difference(&before, &bench.screen.picture()) > 0.02);

    fs::remove_file(&red).unwrap();
    bench.changed(&left(&red));
    bench.settle();
    assert_eq!(tiles(&bench), ["texture-as-opened"]);
}
