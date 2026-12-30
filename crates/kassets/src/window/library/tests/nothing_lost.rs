//! What goes wrong around the window: the card, the disk, the process and the folder. What was tried
//! or typed is there after each of them.

use super::checks::STOOL;
use super::grid::easel_bench;
use super::kept::{BACK, SEAT, copy_all, on_disk};
use super::scripts::trusted;
use super::typing::{kept_texts, typing, wide};
use super::*;
use crate::window::tests::difference;

/// The sentence under the list.
const AWAY: &str = "The folder is not there any more.";

impl Bench {
    /// The device is lost while the window draws, which then has another one.
    fn loses_the_card(&mut self) {
        self.screen.lose_the_card();
        self.draws_again();
        self.screen.plug_a_card();
        self.draws_again();
        self.settle();
    }

    fn draws_again(&mut self) {
        self.cx.update(|window, _| window.refresh());
        self.cx.run_until_parked();
    }

    /// How many messages say that a trial is not written.
    fn refusals(&self) -> usize {
        let said = self.toasts();
        let of_trial = |it: &&String| it.starts_with("What is tried on chair is not written | ");
        said.iter().filter(of_trial).count()
    }
}

/// A chair and another one, in a folder that is watched for real. The first one is in the picture.
fn two_chairs(cx: &mut TestAppContext) -> (Bench, PathBuf) {
    let mut bench = bench(cx);
    bench.calm(true);
    let folder = bench.folder("opened", &[]);
    for name in ["chair.glb", "other.glb"] {
        fs::copy(demo().join("chair.glb"), folder.join(name)).unwrap();
    }
    bench
        .library
        .update(&mut bench.cx, |library, _| library.watch(|| {}));
    bench.open(&folder);
    bench.wait("the chair", |bench| bench.shown().is_some());
    bench.settle();
    (bench, folder)
}

/// The bytes of what is under a folder, whenever they were written.
fn bytes(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let files = content(folder).into_iter();
    files.map(|(path, (bytes, _))| (path, bytes)).collect()
}

#[gpui_kit::test]
fn a_lost_card_comes_back_with_the_trial(cx: &mut TestAppContext) {
    let (mut bench, folder) = two_chairs(cx);
    bench.draw_whole();
    for key in ["4", "right", "+", "p"] {
        bench.press(key);
    }
    bench.tries(SEAT, 0.5);
    bench.keeps("part-keep", "Blue");
    bench.tries(BACK, 0.25);
    // What was kept is said over the end of the bar, for a while.
    bench.pass(5_000);
    bench.settle();
    bench.compares("other.glb", "");
    bench.wait("the guest", |bench| bench.guest_width().is_some());
    bench.settle();
    let (worn, tried, looks) = (bench.worn(), bench.tried(), bench.looks());
    let (reading, picture) = (bench.reading(), bench.screen.picture());
    assert!(!tried.is_empty() && bench.is_dotted(&folder.join("chair.glb")));

    bench.loses_the_card();
    assert_eq!((bench.worn(), bench.tried()), (worn, tried));
    assert_eq!((bench.looks(), bench.reading()), (looks, reading));
    assert!(bench.guest_width().is_some() && bench.told().is_none());
    // To the pixel: the model, its variant, its trial, the camera and the guest.
    assert_eq!(difference(&picture, &bench.screen.picture()), 0.0);
}

#[gpui_kit::test]
fn a_card_lost_again_and_again_is_said(cx: &mut TestAppContext) {
    let (mut bench, folder) = two_chairs(cx);
    bench.press("p");
    bench.tries(SEAT, 0.5);
    // One that lives ten seconds is a good one, whatever the number of times.
    for _ in 0..4 {
        bench.loses_the_card();
        assert!(!bench.sees("card-lost"));
        bench.pass(11_000);
    }
    for _ in 0..2 {
        bench.loses_the_card();
        assert!(!bench.sees("card-lost"));
    }
    bench.loses_the_card();
    assert!(bench.sees("card-lost"));
    assert!(bench.told().is_none(), "nothing is wrong with the model");

    // It is not tried by itself. The rest of the window goes on.
    let draws = bench.draws();
    bench.draws_again();
    bench.pass(60_000);
    assert_eq!(bench.draws(), draws);
    let chair = folder.join("chair.glb");
    assert!(bench.sees("part-unkept"));
    bench.tries(BACK, 0.25);
    bench.pass(250);
    let tried = bench.tried();
    assert_eq!(on_disk(&bench.home, &chair), tried);
    bench.click_with(&folder.join("other.glb"), Modifiers::none());
    bench.wait("the other chair", |bench| {
        bench.shown().as_deref() == Some("other")
    });
    bench.settle();
    assert!(bench.tried().is_empty());
    assert!(bench.sees("card-lost") && !bench.sees("coming"));
    bench.click_with(&chair, Modifiers::none());
    bench.wait("the chair", |bench| {
        bench.shown().as_deref() == Some("chair")
    });
    bench.settle();
    assert_eq!((bench.tried(), bench.draws()), (tried.clone(), draws));
    let looks = bench.looks();

    bench.click("card-again");
    assert!(!bench.sees("card-lost"));
    assert!(bench.draws() > draws);
    assert_eq!((bench.tried(), bench.looks()), (tried, looks));
    // It is counted from the start again.
    bench.loses_the_card();
    assert!(!bench.sees("card-lost"));
}

/// What OpenGL says of the card where the desktop draws without it.
const LLVMPIPE: &str = "llvmpipe (LLVM 21.1.6, 256 bits)";

/// The page in the place of the picture.
const NO_VULKAN: &str = "no-vulkan";

#[gpui_kit::test]
fn a_window_without_vulkan_says_it_once(cx: &mut TestAppContext) {
    let (mut bench, easel) = easel_bench(None, cx);
    easel.allow(100);
    bench.calm(true);
    bench.screen.draw_with_opengl(Some(LLVMPIPE));
    let folder = bench.folder("opened", &[]);
    for name in ["chair.glb", "other.glb"] {
        fs::copy(demo().join("chair.glb"), folder.join(name)).unwrap();
    }
    assert!(!bench.sees(NO_VULKAN), "there is no model to draw");
    bench.open(&folder);
    bench.wait("the chair", |bench| bench.shown().is_some());
    bench.settle();
    let said = bench.label("no-vulkan-line-0");
    assert!(said.contains(LLVMPIPE), "{said}");

    // Neither the model nor its small picture says it in turn, and the next model says no more.
    bench.click_with(&folder.join("other.glb"), Modifiers::none());
    bench.wait("the other chair", |bench| {
        bench.shown().as_deref() == Some("other")
    });
    bench.settle();
    bench.pass(1_000);
    assert!(bench.sees(NO_VULKAN) && !bench.sees("coming"));
    assert!(!bench.sees("card-lost") && bench.told().is_none());
    assert!(bench.toasts().is_empty());
    assert_eq!((bench.draws(), easel.made()), (0, Vec::new()));

    // A device that has it draws, with nothing to ask for.
    bench.screen.draw_with_opengl(None);
    bench.draws_again();
    bench.settle();
    assert!(!bench.sees(NO_VULKAN) && bench.draws() > 0);
}

#[gpui_kit::test]
fn the_library_and_the_checks_work_without_vulkan(cx: &mut TestAppContext) {
    let (mut bench, folder) = trusted(&[("stool.kasset", STOOL)], cx);
    bench.screen.draw_with_opengl(Some(LLVMPIPE));
    bench.wait("the stool", |bench| bench.shown().is_some());
    bench.draws_again();
    bench.settle();
    let draws = bench.draws();
    assert!(bench.sees(NO_VULKAN));

    // The model is exported, what is tried is written, and the project is checked.
    bench.exports();
    assert!(folder.join("stool.glb").exists());
    bench.tries("stool/top", 0.5);
    bench.pass(250);
    assert!(!on_disk(&bench.home, &folder.join("stool.kasset")).is_empty());
    bench.check();
    bench.until_said("Each of them was read");
    assert_eq!(bench.draws(), draws, "nothing is drawn");
}

/// What a disk refuses is a folder that is locked here. The core has one without room, and a scene
/// of the window one that is full.
#[gpui_kit::test]
fn a_full_disk_keeps_the_trial_and_the_file(cx: &mut TestAppContext) {
    let (mut bench, folder) = two_chairs(cx);
    let chair = folder.join("chair.glb");
    bench.tries(SEAT, 0.5);
    bench.rest();
    let state = state_in(&bench.home).parent().unwrap().to_owned();
    let allow = |mode| {
        for name in ["trials", "folders"] {
            let rights = fs::Permissions::from_mode(mode);
            fs::set_permissions(state.join(name), rights).unwrap();
        }
    };
    let before = bytes(&state);
    allow(0o555);
    bench.press("f");
    bench.tries(BACK, 0.25);
    bench.pass(250);
    let tried = bench.tried();
    assert_eq!(bench.refusals(), 1);
    // It is tried again by itself, and is not said again.
    bench.pass(3_000);
    assert!(bench.refusals() <= 1);
    bench.pass(200_000);
    assert!(bench.refusals() <= 1);
    assert!(bytes(&state) == before, "a file is not as it was");
    assert_eq!(bench.tried(), tried);

    // There is room again, and no hand does anything.
    allow(0o755);
    bench.pass(61_000);
    assert_eq!(on_disk(&bench.home, &chair), tried);
    assert_eq!(bench.stars(&folder), ["chair.glb"]);
    bench.settle();
    assert_eq!(bench.refusals(), 0);
    // Then nothing is written any more.
    let after = content(&state);
    bench.pass(200_000);
    assert!(content(&state) == after, "it is still written");
}

#[gpui_kit::test]
fn a_killed_window_comes_back_as_it_was(cx: &mut TestAppContext) {
    let (mut bench, file) = typing(&wide("1 -- a"), cx);
    // All of it in the same moment.
    bench.types_at(1, "b");
    for key in ["escape", "4", "right", "+"] {
        bench.tap(key);
    }
    bench.tries("stool/foot", 0.5);
    let (tried, looks, tabs) = (bench.tried(), bench.looks(), bench.tabs());
    assert!(!tried.is_empty());
    assert_eq!(tabs.0, ["a"]);
    bench.pass(1_000);

    // The process is killed there: this is all that is left of it.
    let left = tempfile::tempdir().unwrap();
    copy_all(&bench.home.path().join("state"), &left.path().join("state"));
    let _models = bench.close();

    let mut bench = Bench::starts_scripts(left, file.parent().unwrap(), cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    assert_eq!(bench.tabs(), tabs);
    assert_eq!((bench.tried(), bench.looks()), (tried, looks));
    if !bench.is_on_script() {
        bench.press("ctrl-e");
    }
    assert!(bench.text().starts_with("local wide = 1 -- b\n"));
    assert!(bench.is_unsaved(&file));
}

/// A hand that types without a rest is not one that keeps nothing.
#[gpui_kit::test]
fn a_text_is_kept_while_the_hand_types(cx: &mut TestAppContext) {
    let (mut bench, _) = typing(&wide("1 -- a"), cx);
    bench.types_at(1, "b");
    for letter in ["c", "d", "e", "f", "g", "h", "i"] {
        bench.pass(200);
        bench.cx.update(|window, cx| window.input(letter, cx));
        bench.cx.run_until_parked();
    }
    let texts = kept_texts(&state_in(&bench.home));
    let [text] = &texts[..] else {
        panic!("{texts:?}");
    };
    // All but the last second of it, at least.
    let text = fs::read_to_string(text).unwrap();
    assert!(text.contains("local wide = 1 -- bcd"), "{text}");
}

#[gpui_kit::test]
fn a_folder_that_goes_away_and_comes_back(cx: &mut TestAppContext) {
    let (mut bench, folder) = two_chairs(cx);
    bench.press("f");
    bench.tries(SEAT, 0.5);
    bench.pass(250);
    // The watch has begun once it tells of this one.
    let put = |folder: &Path, name: &str| {
        fs::copy(demo().join("chair_simple.glb"), folder.join(name)).unwrap();
    };
    put(&folder, "new.glb");
    bench.wait("the watch", |bench| bench.names().len() == 3);
    let has_answered = |bench: &Bench| bench.read(|library| !library.is_awaiting());
    bench.wait("the loader", has_answered);
    bench.settle();
    let as_it_was = |bench: &mut Bench| {
        let seen = (bench.names(), bench.tabs(), bench.favourites());
        (seen, bench.tried(), bench.reading())
    };
    let before = as_it_was(&mut bench);
    assert_eq!(before.0.0, ["chair", "new", "other"]);

    let away = folder.with_file_name("away");
    fs::rename(&folder, &away).unwrap();
    bench.wait("that it is away", |bench| !bench.foot().is_empty());
    assert_eq!(bench.foot(), AWAY);
    bench.wait("the loader", has_answered);
    // Longer than what is given to a file that is gone. It is said once, and not of the model.
    for _ in 0..3 {
        bench.pass(6_000);
        bench.settle();
    }
    assert_eq!(bench.foot(), AWAY);
    assert!(as_it_was(&mut bench) == before, "something left with it");
    assert!(!bench.is_gone() && bench.told().is_none());
    assert_eq!(bench.toasts(), [] as [String; 0]);
    // The place of a disk is there without it, and holds nothing.
    fs::create_dir(&folder).unwrap();
    bench.pass(6_000);
    assert!(as_it_was(&mut bench) == before && bench.foot() == AWAY);
    fs::remove_dir(&folder).unwrap();

    // It is back, not all as it was.
    put(&away, "lamp.glb");
    fs::remove_file(away.join("new.glb")).unwrap();
    fs::rename(&away, &folder).unwrap();
    bench.pass(3_000);
    bench.wait("the folder", |bench| bench.foot().is_empty());
    bench.wait_for_the_absent();
    assert_eq!(bench.names(), ["chair", "lamp", "other"]);
    let after = as_it_was(&mut bench);
    // What did not change is not read again.
    assert_eq!((&after.1, after.2), (&before.1, before.2));
    assert_eq!((after.0.1, after.0.2), (before.0.1, before.0.2));

    // The watch is the one of the new folder.
    put(&folder, "stool.glb");
    bench.wait("the new watch", |bench| bench.names().len() == 4);
    let first = bench.reading();
    put(&folder, "chair.glb");
    bench.wait("the chair saved again", |bench| bench.reading() != first);
    fs::rename(&folder, &away).unwrap();
    bench.wait("that it is away again", |bench| bench.foot() == AWAY);
}
