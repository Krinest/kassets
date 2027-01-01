//! The mode `Place`: a hand on the pieces of an assembly, by the pointer and the keys. The scripts run for
//! real, and no card is needed: where a piece is shown is asked of the scene.

mod being_made;
mod command;
mod held;
mod home;
mod hung;
mod keys;
mod mended;
mod more;
mod several;
mod several_more;
mod sunk;
mod under;

use gpui_kit::{Modifiers, MouseButton};
use kassets_core::by_hand::{Does, read};
use kassets_core::changes::Target;
use kassets_core::glam::{Mat4, Vec3};
use kassets_core::unsaved::{Text, Unsaved, number_of};

use super::again::saved;
use super::exports::all_of;
use super::kept::copy_all;
use super::line::kept;
use super::scripts::trusted;
use super::typing::kept_texts;
use super::*;

/// What the pieces meet is told in a file of its own.
#[path = "by_hand_said.rs"]
mod said;

pub(super) use more::piles;
pub(super) use said::tabs_to;

/// A slab, a shed with its door, and a row of crates that one line places.
pub(super) const YARD: &str = "\
local crate = require('./yard_crate.kasset')
local shed = require('./yard_shed.kasset')
return ka.model({
version = 1,
make = function()
local things = {
ka.part('slab', { ka.box(10, 0.1, 6):move(0, -0.05, 0) }),
shed:make():move(3, 0, -1.5):named('shed'),
}
for i = 1, 4 do
table.insert(things, crate:make():move(i * 1.5 - 4, 0, 1):named('crate_' .. i))
end
return ka.part('yard', things)
end,
})
";

/// The line that places the crates.
const LOOP: usize = 11;

pub(super) const CRATE: &str = "\
return ka.model({ version = 1, make = function()
return ka.part('crate', { ka.box(0.8, 0.8, 0.8):move(0, 0.4, 0) })
end })
";

pub(super) const SHED: &str = "\
return ka.model({ version = 1, make = function()
return ka.part('shed', {
ka.part('walls', { ka.box(2, 1.6, 1.4):move(0, 0.8, 0) }),
ka.part('door', { ka.box(0.6, 1.2, 0.05):move(0, 0.6, 0.72) }),
})
end })
";

/// Where the second crate is, and the middle of its lid, where it is taken.
pub(super) const SECOND: Vec3 = Vec3::new(-1.0, 0.0, 1.0);
pub(super) const LID: Vec3 = Vec3::new(-1.0, 0.8, 1.0);

/// The yard in its tab, whose script asks for these places when there are some.
pub(super) fn yard_with(places: Option<&str>, cx: &mut TestAppContext) -> (Bench, PathBuf) {
    let asking = YARD.replace(
        "version = 1,\n",
        "version = 1,\nplaced = './yard.placed.toml',\n",
    );
    let mut files = vec![
        (
            "yard.kasset",
            if places.is_some() { &*asking } else { YARD },
        ),
        ("yard_crate.kasset", CRATE),
        ("yard_shed.kasset", SHED),
    ];
    files.extend(places.map(|places| ("yard.placed.toml", places)));
    let (mut bench, folder) = trusted(&files, cx);
    bench.wait("the yard", |bench| bench.shown().as_deref() == Some("yard"));
    bench.resize(1500.0, 1200.0);
    bench.press("enter");
    bench.rests();
    assert_eq!(bench.tabs(), (vec!["yard".to_owned()], 1));
    (bench, folder)
}

/// The same, in the mode.
pub(super) fn placing(cx: &mut TestAppContext) -> (Bench, PathBuf) {
    let (mut bench, folder) = yard_with(None, cx);
    enters(&mut bench);
    (bench, folder)
}

pub(super) fn enters(bench: &mut Bench) {
    bench.press("g");
    assert!(of_view(bench, |view| view.is_ready_to_place()));
}

pub(super) fn of_view<R>(bench: &Bench, read: impl FnOnce(&ModelView) -> R) -> R {
    (bench.library).read_with(&bench.cx, |library, cx| read(library.view.read(cx)))
}

/// The reading that is shown, by its number.
pub(super) fn reading(bench: &Bench) -> u64 {
    of_view(bench, |view| view.shown().expect("a model").read_id())
}

/// Where a part is shown, and whether that is elsewhere than in the model that was made.
fn shown_at(bench: &Bench, name: &str) -> (Mat4, bool) {
    of_view(bench, |view| {
        let shown = view.shown().expect("a model");
        let parts = &shown.read.as_ref().expect("read").model.parts;
        let part = parts.iter().position(|part| part.name == name);
        let part = part.unwrap_or_else(|| panic!("no part is {name}"));
        let moved = view.card().and_then(|card| card.moved(shown.id(), part));
        (moved.unwrap_or(parts[part].world), moved.is_some())
    })
}

pub(super) fn pivot(bench: &Bench, name: &str) -> Vec3 {
    shown_at(bench, name).0.w_axis.truncate()
}

/// Where a place of the model is in the window.
pub(super) fn in_window(bench: &Bench, place: Vec3) -> Point<Pixels> {
    (bench.library).read_with(&bench.cx, |library, cx| {
        let view = library.view.read(cx);
        let (camera, aside) = view.pose.seen(cx.background_executor().now());
        let picture = view.picture();
        let [right, up, back] = camera.axes();
        let seen = 2.0 * (camera.field_of_view.to_radians() / 2.0).tan();
        let away = place - camera.eye();
        let far = -away.dot(back) * seen;
        let height = f32::from(picture.size.height);
        let across = (away.dot(right) / far + aside) * height;
        let down = -away.dot(up) / far * height;
        picture.center() + point(px(across), px(down))
    })
}

pub(super) fn presses_at(bench: &mut Bench, at: Point<Pixels>) {
    let cx = &mut bench.cx;
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
}

pub(super) fn goes_to(bench: &mut Bench, at: Point<Pixels>) {
    let cx = &mut bench.cx;
    cx.simulate_mouse_move(at, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
}

pub(super) fn lets_go(bench: &mut Bench, at: Point<Pixels>) {
    (bench.cx).simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    bench.cx.run_until_parked();
    bench.settle();
}

/// Drags what is seen at a point of the window to another one, by its middle.
pub(super) fn drags(bench: &mut Bench, from: Point<Pixels>, to: Point<Pixels>) {
    presses_at(bench, from);
    goes_to(bench, point((from.x + to.x) / 2.0, (from.y + to.y) / 2.0));
    goes_to(bench, to);
    lets_go(bench, to);
}

/// Drags the second crate by its lid, for its pivot to go there.
pub(super) fn drags_second(bench: &mut Bench, to: Vec3) {
    let ends = [LID, LID + to - SECOND].map(|place| in_window(bench, place));
    drags(bench, ends[0], ends[1]);
}

/// The text of the places that is not saved.
pub(super) fn unsaved(bench: &Bench, folder: &Path) -> Option<String> {
    let file = folder.join("yard.placed.toml");
    of_view(bench, |view| {
        view.draft_of(&file).map(|draft| draft.text.to_string())
    })
}

/// Where the only piece of a text is, and its turn.
#[track_caller]
pub(super) fn only_place(text: &str) -> ([f64; 3], f64) {
    let read = read(text).unwrap();
    let [piece] = &read.pieces[..] else {
        panic!("one piece is placed: {text}");
    };
    assert_eq!(piece.key, "yard/crate_2");
    match &piece.does {
        Does::Moves(moved) => (moved.at.unwrap_or_default(), moved.turn),
        other => panic!("it is moved: {other:?}"),
    }
}

#[track_caller]
pub(super) fn assert_near(found: [f64; 3], expected: Vec3) {
    let expected = expected.as_dvec3().to_array();
    let mut both = found.iter().zip(expected);
    let is_near = both.all(|(found, expected)| (found - expected).abs() < 0.01);
    assert!(is_near, "{found:?}, and not {expected:?}");
}

/// The folder is told that these files were saved, and the script runs again.
pub(super) fn runs_again(bench: &mut Bench, file: &Path) {
    let before = reading(bench);
    // Files are dated by a clock that is a little late.
    thread::sleep(Duration::from_millis(50));
    bench.changed(&saved(file));
    bench.wait("the run", |bench| reading(bench) != before);
    bench.rests();
}

/// What goes with the piece, what it lines up with and what it rests on start from one walk of the model.
#[gpui_kit::test]
fn a_hand_looks_once_at_what_stands(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    let walks = |bench: &Bench| of_view(bench, |view| view.walks());
    let before = walks(&bench);
    let from = in_window(&bench, LID);
    let to = in_window(&bench, LID + Vec3::new(0.0, 0.0, 1.2));
    presses_at(&mut bench, from);
    assert_eq!(walks(&bench), before + 1);
    goes_to(&mut bench, to);
    lets_go(&mut bench, to);
    assert!(unsaved(&bench, &folder).is_some());
    assert_eq!(walks(&bench), before + 1);
}

#[gpui_kit::test]
fn a_piece_moved_without_a_run_is_where_the_script_puts_it(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    let script = folder.join("yard.kasset");
    drags_second(&mut bench, Vec3::new(-1.3, 0.0, 2.3));
    bench.press("r");
    let (by_hand, is_moved) = shown_at(&bench, "crate_2");
    assert!(is_moved, "it is shown where its script put it");
    assert_eq!(shown_at(&bench, "crate_3").0.w_axis.x, 0.5);

    // Nothing is written before it is asked, then the line that asks for the places is too.
    assert_eq!(fs::read_to_string(&script).unwrap(), YARD);
    let text = unsaved(&bench, &folder).expect("it is not saved");
    bench.press("ctrl-s");
    assert_eq!(unsaved(&bench, &folder), None);
    let file = folder.join("yard.placed.toml");
    assert_eq!(fs::read_to_string(&file).unwrap(), text);
    let asking = YARD.replace(
        "version = 1,\n",
        "version = 1,\nplaced = \"./yard.placed.toml\",\n",
    );
    assert_eq!(fs::read_to_string(&script).unwrap(), asking);
    assert_eq!(shown_at(&bench, "crate_2").0, by_hand);

    // To the last bit.
    runs_again(&mut bench, &script);
    assert_eq!(shown_at(&bench, "crate_2"), (by_hand, false));
}

#[gpui_kit::test]
fn no_script_runs_while_a_piece_is_moved(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    let runs = |bench: &Bench| {
        let runs = bench.read(|library| library.making.runs);
        (reading(bench), runs)
    };
    let before = runs(&bench);
    let is_quiet = |bench: &Bench| {
        assert_eq!(runs(bench), before);
        assert!(bench.read(|library| !library.is_awaiting() && !library.loader.is_awaited()));
    };
    let from = in_window(&bench, LID);
    let to = in_window(&bench, LID + Vec3::Z);
    presses_at(&mut bench, from);
    goes_to(&mut bench, to);
    // It follows the pointer, and nothing is written yet.
    assert!(pivot(&bench, "crate_2").distance(SECOND + Vec3::Z) < 0.01);
    assert_eq!(unsaved(&bench, &folder), None);
    is_quiet(&bench);
    lets_go(&mut bench, to);
    assert!(unsaved(&bench, &folder).is_some());
    is_quiet(&bench);
    for key in [
        "right", "alt-up", "pageup", "r", "alt-r", "delete", "ctrl-z", "ctrl-z",
    ] {
        bench.press(key);
        is_quiet(&bench);
    }
    bench.click("places-give-up");
    assert_eq!(unsaved(&bench, &folder), None);
    assert_eq!(pivot(&bench, "crate_2"), SECOND);
    is_quiet(&bench);
}

#[gpui_kit::test]
fn a_piece_slides_on_what_looks_up(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    // On the slab.
    let there = Vec3::new(-1.0, 0.0, 2.2);
    drags_second(&mut bench, there);
    let text = unsaved(&bench, &folder).expect("it moved");
    assert_near(only_place(&text).0, there);
    bench.press("ctrl-z");
    // On the lid of the next one.
    let on_it = Vec3::new(0.5, 0.8, 1.0);
    drags_second(&mut bench, on_it);
    let text = unsaved(&bench, &folder).expect("it moved");
    let (at, turn) = only_place(&text);
    assert_near(at, on_it);
    assert_eq!((at[1], turn), (0.8, 0.0));
    assert!(text.contains("was = [-1, 0, 1]"), "{text}");
}

#[gpui_kit::test]
fn one_gesture_is_one_step_of_the_history(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    drags_second(&mut bench, Vec3::new(-1.0, 0.0, 2.0));
    let moved = unsaved(&bench, &folder);
    assert!(moved.is_some());
    // Beside what is tried on the parts.
    bench.tries("yard/slab", 0.5);
    let tried = bench.tried();
    assert!(!tried.is_empty());
    bench.press("r");
    let turned = unsaved(&bench, &folder);
    assert_eq!(only_place(turned.as_deref().unwrap()).1, 15.0);

    bench.press("ctrl-z");
    assert_eq!(
        (unsaved(&bench, &folder), bench.tried()),
        (moved.clone(), tried.clone())
    );
    bench.press("ctrl-z");
    assert_eq!(unsaved(&bench, &folder), moved);
    assert!(bench.tried().is_empty());
    bench.press("ctrl-z");
    assert_eq!(unsaved(&bench, &folder), None);
    assert_eq!(pivot(&bench, "crate_2"), SECOND);
    for _ in 0..3 {
        bench.press("ctrl-shift-z");
    }
    assert_eq!(
        (unsaved(&bench, &folder), bench.tried()),
        (turned.clone(), tried)
    );

    // What is given up is a step too.
    bench.click("places-give-up");
    assert_eq!(unsaved(&bench, &folder), None);
    bench.press("ctrl-z");
    assert_eq!(unsaved(&bench, &folder), turned);

    // Escape gives back what is held, and it is no step.
    let from = in_window(&bench, pivot(&bench, "crate_3") + Vec3::Y * 0.8);
    presses_at(&mut bench, from);
    goes_to(&mut bench, from + point(px(40.0), px(30.0)));
    assert!(shown_at(&bench, "crate_3").1);
    bench.press("escape");
    lets_go(&mut bench, from);
    assert_eq!(unsaved(&bench, &folder), turned);
    assert_eq!(pivot(&bench, "crate_3").x, 0.5);
}

#[gpui_kit::test]
fn undo_takes_back_what_was_done_last_a_gesture_or_a_category(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    drags_second(&mut bench, Vec3::new(-1.0, 0.0, 2.0));
    let moved = unsaved(&bench, &folder);
    assert!(moved.is_some());
    let is_filed = |folder: &Path| kept(folder).is_some_and(|it| it.contains("Props"));
    bench.press("c");
    bench.write("Props");
    bench.press("enter");
    assert!(is_filed(&folder));

    // The category came last: it goes first, and the gesture stays.
    bench.press("ctrl-z");
    assert!(!is_filed(&folder));
    assert_eq!(unsaved(&bench, &folder), moved);
    bench.press("ctrl-z");
    assert_eq!(unsaved(&bench, &folder), None);
    bench.press("ctrl-shift-z");
    assert_eq!(unsaved(&bench, &folder), moved);

    // A gesture after the category goes before it.
    bench.press("c");
    bench.write("Props");
    bench.press("enter");
    bench.press("r");
    let turned = unsaved(&bench, &folder);
    assert_ne!(turned, moved);
    bench.press("ctrl-z");
    assert_eq!(unsaved(&bench, &folder), moved);
    assert!(is_filed(&folder));
}

/// The yard in the mode, after a window that left the text of a lamp whose script is not there any more.
fn placing_after_a_lamp(cx: &mut TestAppContext) -> (Bench, PathBuf) {
    let (bench, folder) = yard_with(None, cx);
    let home = bench.close();
    let lamp = Text {
        script: folder.join("lamp.kasset"),
        model: folder.join("lamp.kasset"),
        base: number_of(CRATE),
        text: CRATE.into(),
        over: None,
    };
    Unsaved::beside(&state_in(&home)).keep(&lamp).unwrap();
    let mut again = Bench::starts_scripts(home, &folder, cx);
    again.wait("the yard", |bench| bench.shown().as_deref() == Some("yard"));
    again.rests();
    enters(&mut again);
    (again, folder)
}

#[gpui_kit::test]
fn undo_takes_back_what_was_exported_started_or_given_up_after_a_gesture(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    drags_second(&mut bench, Vec3::new(-1.0, 0.0, 2.0));
    let moved = unsaved(&bench, &folder);
    assert!(moved.is_some());

    // The export came last: it goes first, and the gesture stays.
    let before = all_of(&folder);
    bench.exports();
    assert_ne!(all_of(&folder), before);
    bench.press("ctrl-z");
    bench.settle();
    // The export saved the places first, as `Save` does: a save is no step, and it stays.
    let file = folder.join("yard.placed.toml");
    let mut saved: Vec<&PathBuf> = before.keys().chain([&file]).collect();
    saved.sort();
    assert_eq!(all_of(&folder).keys().collect::<Vec<_>>(), saved);
    assert_eq!(fs::read_to_string(&file).ok(), moved);
    assert_ne!(pivot(&bench, "crate_2"), SECOND);

    // So does a script that is started, undone back in the tab of the gesture.
    bench.press("r");
    let turned = unsaved(&bench, &folder);
    assert_ne!(turned, moved);
    bench.press("ctrl-tab");
    bench.rests();
    bench.click("new-script");
    bench.write("lamp");
    bench.press("enter");
    let lamp = folder.join("lamp.kasset");
    assert!(lamp.exists());
    bench.wait_for_the_text();
    bench.press("escape");
    // The script has a tab of its own, after that of the yard.
    bench.press("ctrl-shift-tab");
    bench.wait("the yard", |bench| bench.shown().as_deref() == Some("yard"));
    bench.rests();
    bench.press("ctrl-z");
    bench.settle();
    assert!(!lamp.exists(), "the turn was taken back first");
    assert_eq!(unsaved(&bench, &folder), turned);

    // And a text that is given up.
    drop(bench.close());
    let (mut bench, folder) = placing_after_a_lamp(cx);
    // The gesture keeps a text of the yard beside it: only that of the lamp tells.
    let lamp = folder.join("lamp.kasset");
    let kept = |bench: &Bench| {
        let scripts = Unsaved::beside(&state_in(&bench.home)).scripts().unwrap();
        scripts.contains(&lamp)
    };
    assert!(kept(&bench));
    drags_second(&mut bench, Vec3::new(-1.0, 0.0, 2.0));
    let moved = unsaved(&bench, &folder);
    assert!(moved.is_some());
    bench.click("toast-1-action");
    bench.click("waiting-give-up");
    assert!(!kept(&bench));
    bench.press("ctrl-z");
    bench.settle();
    assert!(kept(&bench), "the gesture was taken back first");
    assert_eq!(unsaved(&bench, &folder), moved);
}

#[gpui_kit::test]
fn an_undo_after_a_save_takes_back_the_gesture(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    let file = folder.join("yard.placed.toml");
    drags_second(&mut bench, Vec3::new(-1.0, 0.0, 2.0));
    let moved = unsaved(&bench, &folder);
    assert!(moved.is_some());
    bench.press("ctrl-s");
    assert_eq!(fs::read_to_string(&file).ok(), moved);

    // A save is no step between two gestures: the gesture goes first, and the file stays.
    bench.press("ctrl-z");
    bench.settle();
    assert_eq!(pivot(&bench, "crate_2"), SECOND);
    assert_eq!(fs::read_to_string(&file).ok(), moved);
    // Once they are all taken back, the keys stay with the history of the tab, as they always did: they
    // do not reach the save.
    bench.press("ctrl-z");
    bench.settle();
    assert_eq!(pivot(&bench, "crate_2"), SECOND);
    assert_eq!(fs::read_to_string(&file).ok(), moved);
}

#[gpui_kit::test]
fn what_is_not_saved_is_there_after_a_crash(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    drags_second(&mut bench, Vec3::new(-1.0, 0.0, 2.0));
    let (text, there) = (unsaved(&bench, &folder), shown_at(&bench, "crate_2").0);
    assert!(text.is_some());
    // What is on the disk now is all that a crash leaves.
    bench.wait("the text on the disk", |bench| {
        kept_texts(&state_in(&bench.home)).len() == 1
    });
    let home = tempfile::tempdir().unwrap();
    copy_all(&bench.home.path().join("state"), &home.path().join("state"));

    let mut again = Bench::starts_scripts(home, &folder, cx);
    again.wait("the yard", |bench| bench.shown().as_deref() == Some("yard"));
    again.wait("the text", |bench| unsaved(bench, &folder).is_some());
    again.rests();
    assert_eq!(unsaved(&again, &folder), text);
    assert_eq!(shown_at(&again, "crate_2").0, there);
    assert!(!folder.join("yard.placed.toml").exists());
    // It is no text whose script is gone, and it is saved as any other.
    again.press("enter");
    again.press("ctrl-s");
    let written = fs::read_to_string(folder.join("yard.placed.toml")).ok();
    assert_eq!(written, text);
}

#[gpui_kit::test]
fn out_of_the_mode_a_drag_turns_the_camera(cx: &mut TestAppContext) {
    let (mut bench, folder) = yard_with(None, cx);
    let looks = bench.looks();
    drags_second(&mut bench, Vec3::new(-1.0, 0.0, 2.0));
    assert_ne!(bench.looks(), looks);
    assert_eq!(unsaved(&bench, &folder), None);

    enters(&mut bench);
    let looks = bench.looks();
    drags_second(&mut bench, Vec3::new(-1.0, 0.0, 2.0));
    assert_eq!(bench.looks(), looks);
    assert!(unsaved(&bench, &folder).is_some());
    // Beside the pieces, the camera turns.
    let corner = of_view(&bench, |view| view.picture().origin) + point(px(20.0), px(20.0));
    drags(&mut bench, corner, corner + point(px(60.0), px(0.0)));
    assert_ne!(bench.looks(), looks);

    bench.press("escape");
    let looks = bench.looks();
    let text = unsaved(&bench, &folder);
    let from = in_window(&bench, pivot(&bench, "crate_4") + Vec3::Y * 0.8);
    drags(&mut bench, from, from + point(px(30.0), px(0.0)));
    assert_ne!(bench.looks(), looks);
    assert_eq!(unsaved(&bench, &folder), text);
}

#[gpui_kit::test]
fn the_mode_is_there_again_when_one_comes_back_to_the_tab(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    let is_placing = |bench: &Bench| of_view(bench, |view| view.is_ready_to_place());
    let leaves_and_comes_back = |bench: &mut Bench| {
        bench.press("ctrl-tab");
        bench.rests();
        assert!(!is_placing(bench), "the library has no mode");
        bench.press("ctrl-tab");
        bench.wait("the yard", |bench| bench.shown().as_deref() == Some("yard"));
        bench.rests();
    };
    leaves_and_comes_back(&mut bench);
    assert!(is_placing(&bench), "Place was left with the tab");
    let looks = bench.looks();
    drags_second(&mut bench, Vec3::new(-1.0, 0.0, 2.0));
    assert_eq!(bench.looks(), looks, "the drag turned the camera");
    assert!(unsaved(&bench, &folder).is_some());

    // Left by hand, it stays left.
    bench.press("g");
    assert!(!is_placing(&bench));
    leaves_and_comes_back(&mut bench);
    assert!(!is_placing(&bench));

    // A script saved wrong while the tab is away shows a page in its place, which does not make the mode
    // forgotten: it is there again once the script is right.
    enters(&mut bench);
    bench.press("ctrl-tab");
    bench.rests();
    let script = folder.join("yard.kasset");
    bench.save(&script, "return = ka.model({})");
    bench.press("ctrl-tab");
    bench.wait("the error", |bench| {
        bench.told().is_some() || bench.wrong().is_some()
    });
    bench.rests();
    bench.save(&script, YARD);
    bench.wait("the yard", |bench| {
        bench.told().is_none() && bench.wrong().is_none() && bench.shown().is_some()
    });
    bench.rests();
    assert!(is_placing(&bench), "the page made the mode forgotten");
}

#[gpui_kit::test]
fn a_piece_of_a_loop_says_that_the_others_stay(cx: &mut TestAppContext) {
    let (mut bench, _) = placing(cx);
    let at = in_window(&bench, LID);
    presses_at(&mut bench, at);
    lets_go(&mut bench, at);
    let said = format!("One of 4 that yard.kasset:{LOOP} places. The others stay.");
    assert_eq!(bench.label("place-origin"), said);
    assert!(!bench.sees("place-alone") && !bench.sees("place-as-script"));

    let others = ["crate_1", "crate_3", "crate_4", "shed"].map(|name| shown_at(&bench, name));
    drags_second(&mut bench, Vec3::new(-1.0, 0.0, 2.0));
    let now = ["crate_1", "crate_3", "crate_4", "shed"].map(|name| shown_at(&bench, name));
    assert_eq!(now, others);
    let alone = "Only the piece moved: yard.kasset does not follow.";
    assert_eq!(bench.label("place-alone"), alone);
    assert_eq!(bench.label("places-unsaved"), "Not saved, 1 piece");
    bench.click("place-as-script");
    assert_eq!(pivot(&bench, "crate_2"), SECOND);
    assert!(!bench.sees("places-unsaved"));
}

#[gpui_kit::test]
fn what_does_not_move_says_why(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    let told = |bench: &Bench| of_view(bench, |view| view.told_by_hand().map(str::to_owned));
    // A drag on the slab turns the camera, and says why the slab stays.
    let looks = bench.looks();
    let slab = in_window(&bench, Vec3::new(-3.0, 0.0, 2.6));
    presses_at(&mut bench, slab);
    let why = "slab is drawn by yard.kasset, not placed: its lines say where";
    assert_eq!(told(&bench).as_deref(), Some(why));
    goes_to(&mut bench, slab + point(px(40.0), px(0.0)));
    lets_go(&mut bench, slab + point(px(40.0), px(0.0)));
    assert_ne!(bench.looks(), looks);

    let choose = |bench: &mut Bench, key: &str| {
        let target = Target::Object(key.to_owned());
        bench.library.update(&mut bench.cx, |library, cx| {
            library.view.update(cx, |view, cx| {
                let row = view.parts.tree().places()[&target];
                view.parts.choose_all(&[row]);
                cx.notify();
            });
        });
        bench.settle();
    };
    choose(&mut bench, "yard/shed/door");
    bench.press("right");
    let why = "door is in yard_shed.kasset: open it to move it there";
    assert_eq!(told(&bench).as_deref(), Some(why));
    assert_eq!(unsaved(&bench, &folder), None);

    // By any of its parts, the pointer has the piece.
    let door = in_window(&bench, pivot(&bench, "shed") + Vec3::new(0.0, 0.9, 0.745));
    drags(&mut bench, door, door + point(px(0.0), px(30.0)));
    let text = unsaved(&bench, &folder).expect("the shed moved");
    assert!(text.contains("key = \"yard/shed\""), "{text}");

    // The last model stays when the script has an error, and nothing of it moves.
    let script = folder.join("yard.kasset");
    bench.save(&script, "return ka.nothing(");
    bench.wait("the error", |bench| {
        of_view(bench, |view| view.wrong().is_some())
    });
    choose(&mut bench, "yard/crate_2");
    bench.press("right");
    let why = "yard.kasset does not run: its pieces can be moved once it does";
    assert_eq!(told(&bench).as_deref(), Some(why));
    assert_eq!(unsaved(&bench, &folder).as_deref(), Some(&*text));
}

#[gpui_kit::test]
fn the_keys_push_turn_and_take_away(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    let at = in_window(&bench, LID);
    presses_at(&mut bench, at);
    lets_go(&mut bench, at);
    let place = |bench: &Bench| only_place(&unsaved(bench, &folder).expect("it moved"));
    bench.press("pageup");
    assert_eq!(place(&bench), ([-1.0, 0.1, 1.0], 0.0));
    bench.press("alt-pagedown");
    assert_eq!(place(&bench), ([-1.0, 0.09, 1.0], 0.0));
    // The other way brings it back where it was, and nothing is said of it any more.
    bench.press("right");
    let there = place(&bench).0;
    let pushed = (there[0] + 1.0).abs() + (there[2] - 1.0).abs();
    assert!((pushed - 0.1).abs() < 1e-9, "{there:?}");
    bench.press("left");
    bench.press("alt-pagedown");
    for _ in 0..8 {
        bench.press("alt-pagedown");
    }
    assert_eq!(unsaved(&bench, &folder), None);

    bench.press("alt-r");
    assert_eq!(place(&bench).1, -15.0);
    bench.press("r");
    assert_eq!(unsaved(&bench, &folder), None);

    // Its ring turns it by five degrees.
    let handle = of_view(&bench, |view| view.ring_handle()).expect("a ring");
    let middle = in_window(&bench, SECOND);
    let beside = in_window(&bench, SECOND + Vec3::X * 1.2);
    assert_ne!(handle, middle);
    drags(&mut bench, handle, beside);
    assert_eq!(place(&bench).1, 90.0);

    bench.press("delete");
    let text = unsaved(&bench, &folder).unwrap();
    assert!(
        text.contains("gone = true") && !text.contains("turn"),
        "{text}"
    );
    assert_eq!(
        bench.label("place-gone"),
        "Taken away by hand. The script still gives it."
    );
    bench.click("place-back");
    assert_eq!(unsaved(&bench, &folder), None);
}

#[gpui_kit::test]
fn a_piece_that_the_run_took_away_comes_back_with_a_run(cx: &mut TestAppContext) {
    let gone = "version = 1\n\n[[placed]]\nkey = \"yard/crate_3\"\ngone = true\n";
    let (mut bench, folder) = yard_with(Some(gone), cx);
    let has_it = |bench: &Bench| {
        of_view(bench, |view| {
            let shown = view.shown().unwrap();
            shown
                .facts
                .parts
                .iter()
                .any(|part| part.path == "yard/crate_3")
        })
    };
    assert!(!has_it(&bench));
    enters(&mut bench);
    if !bench.sees("by-hand-note") {
        bench.press("p");
    }
    assert_eq!(bench.label("by-hand-note"), "1 piece, in yard.placed.toml.");
    bench.click("by-hand-back-0");
    assert_eq!(unsaved(&bench, &folder).as_deref(), Some("version = 1\n"));
    bench.wait("the run", has_it);
    bench.rests();
    // As saved again, the script runs with what the disk has.
    bench.press("ctrl-z");
    assert_eq!(unsaved(&bench, &folder), None);
    bench.wait("the other run", |bench| !has_it(bench));
    assert_eq!(
        fs::read_to_string(folder.join("yard.placed.toml")).unwrap(),
        gone
    );
}

#[gpui_kit::test]
fn a_file_that_changes_under_a_hand_asks(cx: &mut TestAppContext) {
    let first = "version = 1\n\n[[placed]]\nkey = \"yard/crate_2\"\nat = [-1, 0, 2]\n";
    let other = first.replace("-1, 0, 2", "-2, 0, 2");
    let (mut bench, folder) = yard_with(Some(first), cx);
    let file = folder.join("yard.placed.toml");
    enters(&mut bench);
    let at = in_window(&bench, Vec3::new(-1.0, 0.8, 2.0));
    presses_at(&mut bench, at);
    lets_go(&mut bench, at);
    bench.press("r");
    let mine = unsaved(&bench, &folder).expect("it is turned");

    bench.save(&file, &other);
    bench.rests();
    assert_eq!(
        bench.label("places-moved"),
        "yard.placed.toml changed on the disk: crate_2 was changed here and there"
    );
    // It is asked: `Save` does not choose.
    bench.press("ctrl-s");
    assert_eq!(fs::read_to_string(&file).unwrap(), other);
    bench.click("places-take");
    assert_eq!(unsaved(&bench, &folder), None);
    assert!(!bench.sees("places-moved"));
    assert_eq!(pivot(&bench, "crate_2").x, -2.0);
    // What was done here is a step back, and is then to be saved over what is there.
    bench.press("ctrl-z");
    assert_eq!(unsaved(&bench, &folder).as_ref(), Some(&mine));
    bench.press("ctrl-s");
    assert_eq!(fs::read_to_string(&file).unwrap(), mine);
}
