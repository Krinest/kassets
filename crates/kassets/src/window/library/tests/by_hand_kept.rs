//! What becomes of the text of the places that a hand gives: saved, taken back, given up, exported and
//! found again. Nothing of it is written, lost or left out without a word.

use std::os::unix::fs::symlink;

use gpui_kit::{KeyDownEvent, Keystroke};
use kassets_core::by_hand::MOST_BYTES;
use kassets_render::EyeLevel;

use super::again::{came, saved};
use super::by_hand::{
    CRATE, LID, SECOND, SHED, YARD, assert_near, drags, drags_second, enters, goes_to, in_window,
    lets_go, of_view, only_place, pivot, placing, presses_at, reading, runs_again, unsaved,
    yard_with,
};
use super::kept::copy_all;
use super::references::picture;
use super::scripts::trusted;
use super::typing::kept_texts;
use super::*;
use crate::window::pose::Act;
use crate::window::trials::Way;

/// The line that asks for the places, as `Save` writes it.
const LINE: &str = "placed = \"./yard.placed.toml\",\n";

/// The second crate, half a metre nearer.
const NEARER: &str = "version = 1\n\n[[placed]]\nkey = \"yard/crate_2\"\nat = [-1, 0, 1.5]\n";

const BY_HAND: &str = "Written by the hand on the picture, and by ka place";

/// Where the crate goes in most of these.
const THERE: Vec3 = Vec3::new(-1.0, 0.0, 2.0);

fn asking(yard: &str) -> String {
    yard.replacen("version = 1,\n", &format!("version = 1,\n{LINE}"), 1)
}

/// The text of a file that is not saved.
fn draft(bench: &Bench, file: &Path) -> Option<String> {
    of_view(bench, |view| {
        view.draft_of(file).map(|draft| draft.text.to_string())
    })
}

fn told(bench: &Bench) -> Option<String> {
    of_view(bench, |view| view.told_by_hand().map(str::to_owned))
}

/// Chooses the crate that is there, by its lid.
fn picks(bench: &mut Bench, place: Vec3) {
    let at = in_window(bench, place + Vec3::Y * 0.8);
    presses_at(bench, at);
    lets_go(bench, at);
}

/// The last thing that was done in the library is taken back.
fn takes_back(bench: &mut Bench) {
    bench.library.update(&mut bench.cx, Library::undo);
    bench.settle();
}

fn travels(bench: &mut Bench, way: Way) {
    bench.library.update(&mut bench.cx, |library, cx| {
        library.travel(way, cx);
    });
    bench.settle();
}

#[track_caller]
fn assert_said(bench: &Bench, begins: &str) {
    let said = bench.toasts();
    assert!(said.iter().any(|it| it.starts_with(begins)), "{said:?}");
}

/// The tab of the yard is left for a crate in the library, and is shown again.
fn leaves_and_comes_back(bench: &mut Bench, folder: &Path) {
    bench.press("ctrl-tab");
    let row = folder.join("yard_crate.kasset");
    bench.click(&format!("model-{}", row.display()));
    bench.wait("the crate", |bench| {
        bench.shown().as_deref() == Some("yard_crate")
    });
    bench.rests();
    bench.press("ctrl-tab");
    bench.wait("the yard", |bench| bench.shown().as_deref() == Some("yard"));
    bench.rests();
}

#[gpui_kit::test]
fn a_gesture_is_taken_back_before_what_was_kept(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    picks(&mut bench, SECOND);
    bench.press("e");
    bench.does(Act::Eyes(EyeLevel {
        height: 1.2,
        distance: 1.4,
        field_of_view: 50.0,
    }));
    bench.press("3");
    bench.keeps_view("From the gate");
    let views = || fs::read_dir(folder.join("kassets/views")).unwrap().count();
    assert_eq!(views(), 1);

    bench.press("right");
    assert!(unsaved(&bench, &folder).is_some());
    bench.press("ctrl-z");
    assert_eq!((unsaved(&bench, &folder), views()), (None, 1));
    assert_eq!(pivot(&bench, "crate_2"), SECOND);
}

#[gpui_kit::test]
fn a_text_that_places_nothing_is_that_of_the_command(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    let file = folder.join("yard.placed.toml");
    // Brought back before it is saved: no file is made where none was.
    drags_second(&mut bench, THERE);
    bench.press("ctrl-z");
    assert_eq!(unsaved(&bench, &folder), None);
    bench.press("ctrl-s");
    assert!(!file.exists());

    // Once it is there, the way back leaves what `ka place --as-script` leaves in it.
    drags_second(&mut bench, THERE);
    bench.press("ctrl-s");
    assert!(file.exists());
    bench.press("ctrl-z");
    assert_eq!(unsaved(&bench, &folder).as_deref(), Some("version = 1\n"));
    assert_eq!(pivot(&bench, "crate_2"), SECOND);
    bench.press("ctrl-s");
    assert_eq!(fs::read_to_string(&file).unwrap(), "version = 1\n");
    assert_eq!(unsaved(&bench, &folder), None);
    // The step is still there to be done again.
    bench.press("ctrl-shift-z");
    assert!(unsaved(&bench, &folder).is_some_and(|text| text.contains("crate_2")));
}

#[gpui_kit::test]
fn the_first_save_is_taken_back_whole_or_not_at_all(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    let (script, file) = (folder.join("yard.kasset"), folder.join("yard.placed.toml"));
    drags_second(&mut bench, THERE);
    let text = unsaved(&bench, &folder);
    bench.press("ctrl-s");
    assert_eq!(fs::read_to_string(&script).unwrap(), asking(YARD));
    assert_eq!(fs::read_to_string(&file).ok(), text);

    takes_back(&mut bench);
    assert_eq!(fs::read_to_string(&script).unwrap(), YARD);
    assert!(!file.exists());
    assert_eq!(unsaved(&bench, &folder), text);

    // The places are those of another tool since: the line that asks for them stays with them.
    bench.press("ctrl-s");
    assert_eq!(fs::read_to_string(&file).ok(), text);
    fs::write(&file, NEARER).unwrap();
    takes_back(&mut bench);
    assert_eq!(fs::read_to_string(&script).unwrap(), asking(YARD));
    assert_eq!(fs::read_to_string(&file).unwrap(), NEARER);
    let said = "Nothing was undone | yard.placed.toml: It was changed elsewhere since it was saved. \
                The others are left with it.";
    assert_said(&bench, said);
}

#[gpui_kit::test]
fn a_script_and_its_places_are_saved_and_taken_back_together(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    let (script, file) = (folder.join("yard.kasset"), folder.join("yard.placed.toml"));
    drags_second(&mut bench, THERE);
    let text = unsaved(&bench, &folder);
    bench.press("ctrl-e");
    bench.types_at(4, ";");
    bench.settle();
    bench.rests();
    let typed = YARD.replacen("version = 1,", "version = 1;", 1);
    assert_eq!(draft(&bench, &script).as_deref(), Some(&*typed));

    let asks = "What is typed in yard.kasset and what was placed by hand are not saved.";
    bench.press("ctrl-w");
    let sentence = bench.read(|library| library.closing.sentence());
    assert!(sentence.starts_with(asks), "{sentence}");
    bench.click("leave-action");
    bench.is_done();
    let both = typed.replacen("version = 1;\n", &format!("version = 1;\n{LINE}"), 1);
    assert_eq!(fs::read_to_string(&script).unwrap(), both);
    assert_eq!(fs::read_to_string(&file).ok(), text);
    assert!(bench.tabs().0.is_empty());
    assert_said(&bench, "2 files saved");

    // One undo has both files, and both texts, as they were.
    bench.press("ctrl-z");
    bench.is_done();
    assert_eq!(fs::read_to_string(&script).unwrap(), YARD);
    assert!(!file.exists());
    assert_eq!(draft(&bench, &script), Some(typed.clone()));
    assert_eq!(bench.text(), typed);
    assert_eq!(unsaved(&bench, &folder), text);

    // One of them is another one on the disk: the other is not saved alone.
    fs::write(&file, NEARER).unwrap();
    bench.press("ctrl-w");
    bench.click("leave-action");
    bench.is_done();
    assert_eq!(fs::read_to_string(&script).unwrap(), YARD);
    assert_eq!(fs::read_to_string(&file).unwrap(), NEARER);
    assert_eq!(bench.tabs().0, ["yard"]);
    assert_said(&bench, "yard.placed.toml is not saved | ");

    // Not saved, it is said as it was made.
    bench.press("ctrl-w");
    bench.click("leave-danger");
    assert_said(
        &bench,
        "yard closed | What was typed and placed by hand in it is not saved.",
    );
}

#[gpui_kit::test]
fn an_export_has_the_places_that_are_seen(cx: &mut TestAppContext) {
    let (mut bench, folder) = yard_with(Some("version = 1\n"), cx);
    let file = folder.join("yard.placed.toml");
    let place_in = |name: &str| {
        let project = Folder::open(&folder).unwrap();
        let path = folder.join(name);
        let read = kassets_core::read_model(&project, &path, &Limits::default()).unwrap();
        let mut parts = read.model.parts.iter();
        let part = parts.find(|part| part.name == "crate_2").expect("a crate");
        part.world.w_axis.truncate().to_array().map(f64::from)
    };
    enters(&mut bench);
    drags_second(&mut bench, THERE);
    let text = unsaved(&bench, &folder);
    bench.click("export-pill");
    assert_eq!(bench.label("export-first"), "First saves yard.placed.toml");
    bench.click("export-do");
    bench.is_done();
    assert_eq!(fs::read_to_string(&file).ok(), text);
    assert_said(&bench, "yard.glb exported | yard.placed.toml saved");
    assert_near(place_in("yard.glb"), THERE);

    // It is moved again, and seen in a town that places the yard.
    let (here, there) = (pivot(&bench, "crate_2"), Vec3::new(-1.0, 0.0, 2.4));
    let ends = [here, there].map(|place| in_window(&bench, place + Vec3::Y * 0.8));
    drags(&mut bench, ends[0], ends[1]);
    let text = unsaved(&bench, &folder);
    assert!(text.is_some());
    let town = folder.join("town.kasset");
    let script = "local yard = require('./yard.kasset')\n\
                  return ka.model({ version = 1, make = function()\n\
                  return ka.part('town', { yard:make():move(20, 0, 0) })\n\
                  end })\n";
    fs::write(&town, script).unwrap();
    bench.changed(&came(&town));
    bench.wait("the town", |bench| {
        bench.names().iter().any(|name| name == "town")
    });
    bench.settle();
    bench.press("ctrl-tab");
    bench.double_click(&format!("model-{}", town.display()));
    bench.wait("the town", |bench| bench.shown().as_deref() == Some("town"));
    bench.rests();
    let seen = there + Vec3::X * 20.0;
    assert!(pivot(&bench, "crate_2").distance(seen) < 0.01);

    bench.click("export-pill");
    assert_eq!(bench.label("export-first"), "First saves yard.placed.toml");
    bench.click("export-do");
    bench.is_done();
    assert_eq!(fs::read_to_string(&file).ok(), text);
    assert_said(&bench, "town.glb exported | yard.placed.toml saved");
    assert_near(place_in("town.glb"), seen);
}

/// A window on the yard whose script another tool renamed, while a crate that was moved is not saved.
fn without_its_script(cx: &mut TestAppContext) -> (Bench, PathBuf, String) {
    let (mut bench, folder) = placing(cx);
    drags_second(&mut bench, THERE);
    let text = unsaved(&bench, &folder).expect("it moved");
    let home = bench.close();
    let script = folder.join("yard.kasset");
    fs::rename(&script, folder.join("old_yard.kasset")).unwrap();
    let mut again = Bench::starts_scripts(home, &folder, cx);
    // Its tab comes back and waits for its script: no model is shown.
    again.wait("what is said", |bench| !bench.toasts().is_empty());
    again.rests();
    let said = "The model of yard.placed.toml is not there any more | What was placed by hand and not \
                saved is kept.";
    assert_eq!(again.toasts(), [said]);
    (again, folder, text)
}

#[gpui_kit::test]
fn places_without_their_model_are_said(cx: &mut TestAppContext) {
    let (mut bench, folder, text) = without_its_script(cx);
    let file = folder.join("yard.placed.toml");
    bench.click("toast-1-action");
    assert_eq!(bench.label("waiting-place"), "yard.placed.toml");
    // Something is at its place: it is left.
    fs::write(&file, NEARER).unwrap();
    bench.click("waiting-save");
    assert_eq!(fs::read_to_string(&file).unwrap(), NEARER);
    let said = "yard.placed.toml is not saved | Something is at its place: it is left as it is. What was \
                placed is still here.";
    assert_said(&bench, said);

    fs::remove_file(&file).unwrap();
    bench.click("waiting-save");
    assert_eq!(fs::read_to_string(&file).unwrap(), text);
    assert!(!bench.sees("waiting"));
    assert_eq!(unsaved(&bench, &folder), None);
    takes_back(&mut bench);
    assert!(!file.exists());
    assert_eq!(unsaved(&bench, &folder), Some(text));
}

#[gpui_kit::test]
fn places_whose_model_came_back_wait_in_its_tab(cx: &mut TestAppContext) {
    let (mut bench, folder, text) = without_its_script(cx);
    bench.click("toast-1-action");
    fs::rename(folder.join("old_yard.kasset"), folder.join("yard.kasset")).unwrap();
    bench.click("waiting-save");
    // Nobody would ask for the file yet: it is not made.
    assert!(!folder.join("yard.placed.toml").exists() && !bench.sees("waiting"));
    assert_said(&bench, "yard.kasset is there again | ");
    assert_eq!(bench.tabs().0, ["yard"]);
    assert_eq!(unsaved(&bench, &folder), Some(text));
}

#[gpui_kit::test]
fn a_tab_that_is_shown_again_has_its_places(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    drags_second(&mut bench, THERE);
    let text = unsaved(&bench, &folder);
    let moved = pivot(&bench, "crate_2");

    // Beside their text.
    bench.press("ctrl-e");
    bench.click("script-tabs-yard.placed.toml");
    leaves_and_comes_back(&mut bench, &folder);
    assert_eq!(pivot(&bench, "crate_2"), moved);
    let tabs = ["yard.kasset", "yard.placed.toml"].map(str::to_owned);
    assert_eq!(bench.script_tabs().0[..1], tabs[..1]);
    assert_eq!(bench.script_tabs().0.last(), tabs.last());
    assert_eq!(bench.label("script-over-line"), BY_HAND);
    bench.click("script-back");
    assert_eq!(unsaved(&bench, &folder), None);
    assert_eq!(pivot(&bench, "crate_2"), SECOND);
    travels(&mut bench, Way::Undo);
    assert_eq!(unsaved(&bench, &folder), text);

    // Beside the parts.
    bench.press("ctrl-e");
    leaves_and_comes_back(&mut bench, &folder);
    assert_eq!(pivot(&bench, "crate_2"), moved);
    if !bench.sees("places-give-up") {
        bench.press("p");
    }
    bench.click("places-give-up");
    assert_eq!(unsaved(&bench, &folder), None);
    assert_eq!(pivot(&bench, "crate_2"), SECOND);
}

#[gpui_kit::test]
fn a_step_taken_back_during_a_save_is_over_what_was_saved(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    drags_second(&mut bench, THERE);
    let (text, moved) = (unsaved(&bench, &folder), pivot(&bench, "crate_2"));
    // The second key comes before anything of the save could be done.
    for key in ["ctrl-s", "ctrl-z"] {
        bench.cx.update(|window, cx| window.press(key, cx));
    }
    bench.settle();
    let file = folder.join("yard.placed.toml");
    assert_eq!(fs::read_to_string(&file).ok(), text);
    assert_eq!(unsaved(&bench, &folder).as_deref(), Some(""));
    assert_eq!(pivot(&bench, "crate_2"), SECOND);
    // Done again, it is as it was saved.
    bench.press("ctrl-shift-z");
    assert_eq!(unsaved(&bench, &folder), None);
    assert_eq!(pivot(&bench, "crate_2"), moved);
}

#[gpui_kit::test]
fn what_is_read_before_a_save_does_not_take_its_place(cx: &mut TestAppContext) {
    let (mut bench, folder) = yard_with(Some(NEARER), cx);
    let file = folder.join("yard.placed.toml");
    enters(&mut bench);
    picks(&mut bench, SECOND + Vec3::Z * 0.5);
    // Which of the two ends first is drawn: more than one is needed to see each.
    for _ in 0..8 {
        let before = fs::read_to_string(&file).unwrap();
        bench.press("r");
        let text = unsaved(&bench, &folder).expect("it is turned");
        bench.library.update(&mut bench.cx, |library, cx| {
            library.changed(&saved(&file), cx);
        });
        bench.cx.update(|window, cx| window.press("ctrl-s", cx));
        bench.settle();
        bench.rests();
        assert_eq!(fs::read_to_string(&file).unwrap(), text);
        assert_eq!(unsaved(&bench, &folder), None);
        // The step that leads to it is still there.
        bench.press("ctrl-z");
        assert_eq!(unsaved(&bench, &folder), Some(before));
        bench.press("ctrl-shift-z");
        assert_eq!(unsaved(&bench, &folder), None);
    }
}

#[gpui_kit::test]
fn a_run_during_a_drag_moves_the_piece_that_is_held(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    let script = folder.join("yard.kasset");
    let from = in_window(&bench, LID);
    let half = in_window(&bench, LID + Vec3::Z * 0.5);
    presses_at(&mut bench, from);
    goes_to(&mut bench, half);
    // A part more, before the crates.
    let post = "ka.part('post', { ka.box(0.1, 1, 0.1):move(-4, 0.5, -2) }),\nka.part('slab'";
    let before = reading(&bench);
    bench.save(&script, &YARD.replacen("ka.part('slab'", post, 1));
    bench.wait("the run", |bench| reading(bench) != before);
    let to = in_window(&bench, LID + Vec3::Z);
    goes_to(&mut bench, to);
    lets_go(&mut bench, to);
    let text = unsaved(&bench, &folder).expect("it moved");
    assert_near(only_place(&text).0, THERE);
    assert!(text.contains("was = [-1, 0, 1]"), "{text}");
}

#[gpui_kit::test]
fn a_piece_that_goes_away_during_a_drag_is_said(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    let script = folder.join("yard.kasset");
    let from = in_window(&bench, LID);
    let to = in_window(&bench, LID + Vec3::Z);
    presses_at(&mut bench, from);
    goes_to(&mut bench, to);
    let before = reading(&bench);
    bench.save(&script, &YARD.replacen("i = 1, 4", "i = 1, 1", 1));
    bench.wait("the run", |bench| reading(bench) != before);
    lets_go(&mut bench, to);
    assert_eq!(unsaved(&bench, &folder), None);
    let why = "crate_2 is not placed by yard.kasset any more: it was not moved";
    assert_eq!(told(&bench).as_deref(), Some(why));
}

#[gpui_kit::test]
fn what_cannot_be_read_is_not_given_up(cx: &mut TestAppContext) {
    let (mut bench, folder) = yard_with(Some(NEARER), cx);
    let file = folder.join("yard.placed.toml");
    enters(&mut bench);
    picks(&mut bench, SECOND + Vec3::Z * 0.5);
    bench.press("r");
    let text = unsaved(&bench, &folder);
    assert!(text.is_some());
    let theirs = b"version = 1 # caf\xe9\n";
    fs::write(&file, theirs).unwrap();
    bench.changed(&saved(&file));
    bench.settle();
    bench.rests();

    bench.click("places-give-up");
    assert_eq!(unsaved(&bench, &folder), text);
    let why = "yard.placed.toml cannot be read. It is not UTF-8.";
    assert_said(&bench, &format!("The places are not given up | {why}"));
    let is_said = |it: &String| it.starts_with("The places are those that were saved");
    assert!(!bench.toasts().iter().any(is_said));
    bench.press("ctrl-s");
    assert_eq!(fs::read(&file).unwrap(), theirs);
    assert_said(
        &bench,
        "yard.placed.toml is not saved | It is not UTF-8 on the disk any more.",
    );
}

#[gpui_kit::test]
fn a_gesture_says_why_the_places_are_not_read(cx: &mut TestAppContext) {
    let (mut bench, folder) = yard_with(None, cx);
    let file = folder.join("yard.placed.toml");
    fs::write(&file, b"version = 1 # caf\xe9\n").unwrap();
    bench.press("g");
    picks(&mut bench, SECOND);
    bench.press("r");
    let why = "yard.placed.toml cannot be read. It is not UTF-8.";
    assert_eq!(told(&bench).as_deref(), Some(why));
    assert_eq!(unsaved(&bench, &folder), None);

    // A link to a file of another kind is refused, as the script does: nothing is written there.
    bench.press("g");
    fs::remove_file(&file).unwrap();
    let other = folder.join("notes.toml");
    fs::write(&other, "version = 1\n").unwrap();
    symlink(&other, &file).unwrap();
    bench.changed(&saved(&file));
    bench.settle();
    bench.press("g");
    picks(&mut bench, SECOND);
    bench.press("r");
    let why = "yard.placed.toml is a link to a file whose name does not end with .placed.toml";
    assert_eq!(told(&bench).as_deref(), Some(why));
    bench.press("ctrl-s");
    assert_eq!(fs::read_to_string(&other).unwrap(), "version = 1\n");
    assert_eq!(draft(&bench, &other), None);
}

#[gpui_kit::test]
fn places_that_no_script_asks_for_any_more_are_not_the_others(cx: &mut TestAppContext) {
    let yard = asking(YARD).replace("yard.placed.toml", "layout.placed.toml");
    let files = [
        ("yard.kasset", &*yard),
        ("yard_crate.kasset", CRATE),
        ("yard_shed.kasset", SHED),
        ("layout.placed.toml", NEARER),
    ];
    let (mut bench, folder) = trusted(&files, cx);
    bench.wait("the yard", |bench| bench.shown().as_deref() == Some("yard"));
    bench.resize(1500.0, 1200.0);
    bench.press("enter");
    bench.rests();
    enters(&mut bench);
    picks(&mut bench, SECOND + Vec3::Z * 0.5);
    bench.press("r");
    let layout = folder.join("layout.placed.toml");
    let text = draft(&bench, &layout);
    assert!(text.is_some());

    // The line goes: the pieces are where the script has them, and a hand writes in the file beside it.
    let (script, before) = (folder.join("yard.kasset"), reading(&bench));
    bench.save(&script, YARD);
    bench.wait("the run", |bench| reading(bench) != before);
    bench.rests();
    assert_eq!(pivot(&bench, "crate_2"), SECOND);
    bench.press("r");
    let own = unsaved(&bench, &folder);
    assert!(own.is_some());
    assert_eq!(draft(&bench, &layout), text);

    // Its text is in its tab, and is no script that is gone.
    bench.press("ctrl-e");
    bench.click("script-tabs-layout.placed.toml");
    assert_eq!(bench.label("script-over-line"), BY_HAND);
    bench.click("script-save");
    assert_eq!(fs::read_to_string(&layout).unwrap(), NEARER);
    assert_said(
        &bench,
        "layout.placed.toml is not saved | No script asks for it any more: yard.kasset did.",
    );
    bench.click("script-back");
    assert_eq!(draft(&bench, &layout), None);
    assert_said(
        &bench,
        "The places of layout.placed.toml are those that were saved",
    );
    assert_eq!(unsaved(&bench, &folder), own);

    // No step of the other file is one of this one.
    for _ in 0..2 {
        travels(&mut bench, Way::Undo);
        assert_eq!(unsaved(&bench, &folder), None);
    }
}

#[gpui_kit::test]
fn a_save_that_is_refused_writes_nothing(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    let (script, file) = (folder.join("yard.kasset"), folder.join("yard.placed.toml"));
    drags_second(&mut bench, THERE);
    let text = unsaved(&bench, &folder);
    let is_left = |bench: &Bench, yard: &str| {
        assert_eq!(fs::read_to_string(&script).unwrap(), yard);
        assert!(!file.exists());
        assert_eq!(unsaved(bench, &folder), text);
    };

    // The script cannot have its line.
    fs::set_permissions(&script, fs::Permissions::from_mode(0o444)).unwrap();
    bench.press("ctrl-s");
    is_left(&bench, YARD);
    assert_said(
        &bench,
        "yard.placed.toml is not saved | Yard.kasset: it cannot be written: ",
    );
    fs::set_permissions(&script, fs::Permissions::from_mode(0o644)).unwrap();

    // It is not sure where the line goes, and one in a comment is none.
    let unsure = YARD
        .replacen("return ka.model({", "local said = {", 1)
        .replacen(
            "end,\n})",
            "end,\n}\n-- placed = './yard.placed.toml',\nreturn ka.model(said)",
            1,
        );
    fs::write(&script, &unsure).unwrap();
    runs_again(&mut bench, &script);
    bench.press("ctrl-s");
    is_left(&bench, &unsure);
    assert_said(
        &bench,
        "yard.placed.toml is not saved | It is not sure where yard.kasset is to ask for its places",
    );

    // The script has a text of its own, which is to be saved first.
    fs::write(&script, YARD).unwrap();
    runs_again(&mut bench, &script);
    bench.press("ctrl-e");
    bench.types_at(4, ";");
    bench.settle();
    bench.rests();
    bench.press("ctrl-e");
    if !bench.sees("places-save") {
        bench.press("p");
    }
    bench.click("places-save");
    is_left(&bench, YARD);
    assert_said(
        &bench,
        "yard.placed.toml is not saved | Yard.kasset has a text that is not saved",
    );
}

#[gpui_kit::test]
fn mine_is_kept_over_what_is_there(cx: &mut TestAppContext) {
    let (mut bench, folder) = yard_with(Some(NEARER), cx);
    let file = folder.join("yard.placed.toml");
    enters(&mut bench);
    picks(&mut bench, SECOND + Vec3::Z * 0.5);
    bench.press("r");
    let mine = unsaved(&bench, &folder).expect("it is turned");
    let theirs = NEARER.replace("1.5]", "2.5]");
    bench.save(&file, &theirs);
    bench.rests();
    bench.click("places-mine");
    // It is still to be saved.
    assert_eq!(fs::read_to_string(&file).unwrap(), theirs);
    assert_eq!(unsaved(&bench, &folder).as_ref(), Some(&mine));
    bench.press("ctrl-s");
    assert_eq!(fs::read_to_string(&file).unwrap(), mine);
    assert_eq!(unsaved(&bench, &folder), None);

    // The question of the tab, and what it says once they are thrown away.
    bench.press("r");
    bench.press("ctrl-w");
    let sentence = bench.read(|library| library.closing.sentence());
    let asks = "What was placed by hand is not saved in yard.placed.toml.";
    assert!(sentence.starts_with(asks), "{sentence}");
    bench.click("leave-danger");
    bench.is_done();
    assert_eq!(fs::read_to_string(&file).unwrap(), mine);
    assert_said(
        &bench,
        "yard closed | What was placed by hand in it is not saved.",
    );
}

/// What `ka place` writes of the last crate of the row.
const FOURTH: &str = "\n[[placed]]\nkey = \"yard/crate_4\"\nat = [2, 0, 2]\nwas = [2, 0, 1]\n";

/// What is said once the fourth crate was joined.
const JOINED: &str =
    "yard.placed.toml changed on the disk: crate_4 is as on the disk, yours are kept";

/// Turns the third crate, and gives the text that is then not saved.
fn turns_third(bench: &mut Bench, folder: &Path) -> String {
    picks(bench, SECOND + Vec3::X * 1.5);
    bench.press("r");
    let mine = unsaved(bench, folder).expect("it is turned");
    assert!(mine.contains("yard/crate_3"), "{mine}");
    mine
}

/// The second crate as another tool moved it, and what is then asked.
const FARTHER: &str = "version = 1\n\n[[placed]]\nkey = \"yard/crate_2\"\nat = [-1, 0, 2.5]\n";
const ASKED: &str = "yard.placed.toml changed on the disk: crate_2 was changed here and there";

/// The yard with the second crate nearer, in the mode.
fn nearer(cx: &mut TestAppContext) -> (Bench, PathBuf, PathBuf) {
    let (mut bench, folder) = yard_with(Some(NEARER), cx);
    let file = folder.join("yard.placed.toml");
    enters(&mut bench);
    (bench, folder, file)
}

/// The second crate is turned, then the third one, and another tool places the fourth one. The text of after the
/// first turn, and that of after both.
fn joins(bench: &mut Bench, folder: &Path) -> [String; 2] {
    picks(bench, SECOND + Vec3::Z * 0.5);
    bench.press("r");
    let first = unsaved(bench, folder).expect("it is turned");
    let mine = turns_third(bench, folder);
    bench.save(
        &folder.join("yard.placed.toml"),
        &format!("{NEARER}{FOURTH}"),
    );
    bench.wait("what is said of both", |bench| {
        told(bench).as_deref() == Some(JOINED)
    });
    bench.rests();
    let both = format!("{mine}{FOURTH}");
    assert_eq!(unsaved(bench, folder).as_ref(), Some(&both));
    [first, mine]
}

/// The key goes on, as when it is held.
fn holds(bench: &mut Bench, key: &'static str, times: usize) {
    for _ in 0..times {
        bench.cx.simulate_event(KeyDownEvent {
            keystroke: Keystroke::parse(key).unwrap(),
            is_held: true,
            prefer_character_input: false,
        });
        bench.settle();
    }
}

#[gpui_kit::test]
fn two_hands_on_two_pieces_are_both_kept_and_nothing_is_asked(cx: &mut TestAppContext) {
    let (mut bench, folder, file) = nearer(cx);
    let [_, mine] = joins(&mut bench, &folder);
    assert!(!bench.sees("places-moved"));
    assert_eq!(pivot(&bench, "crate_4"), Vec3::new(2.0, 0.0, 2.0));
    bench.press("ctrl-s");
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        format!("{mine}{FOURTH}")
    );
    assert_eq!(unsaved(&bench, &folder), None);
}

#[gpui_kit::test]
fn an_undo_after_a_join_takes_back_the_hand_and_not_the_other_tool(cx: &mut TestAppContext) {
    let (mut bench, folder, file) = nearer(cx);
    let [first, mine] = joins(&mut bench, &folder);
    // A press hushes what was said: it is not said twice.
    picks(&mut bench, SECOND + Vec3::X * 1.5);
    assert_eq!(told(&bench), None);
    bench.press("ctrl-z");
    assert_eq!(told(&bench), None);
    assert!(!bench.sees("places-moved"));
    let one = format!("{first}{FOURTH}");
    assert_eq!(unsaved(&bench, &folder).as_ref(), Some(&one));
    assert_eq!(pivot(&bench, "crate_4"), Vec3::new(2.0, 0.0, 2.0));
    bench.press("ctrl-s");
    assert_eq!(fs::read_to_string(&file).unwrap(), one);

    // So it is after a save.
    bench.press("ctrl-z");
    let theirs = format!("{NEARER}{FOURTH}");
    assert_eq!(unsaved(&bench, &folder).as_ref(), Some(&theirs));
    for _ in 0..2 {
        bench.press("ctrl-shift-z");
    }
    bench.press("ctrl-s");
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        format!("{mine}{FOURTH}")
    );
}

#[gpui_kit::test]
fn a_tool_that_writes_the_same_again_after_a_save_is_said_again(cx: &mut TestAppContext) {
    let (mut bench, folder, file) = nearer(cx);
    joins(&mut bench, &folder);
    bench.press("ctrl-s");
    picks(&mut bench, Vec3::new(2.0, 0.0, 2.0));
    bench.press("r");
    assert_eq!(told(&bench), None);
    bench.save(&file, &format!("{NEARER}{FOURTH}"));
    let said = JOINED.replace("crate_4 is", "crate_2 and crate_3 are");
    bench.wait("what is said of both", |bench| {
        told(bench).as_ref() == Some(&said)
    });
}

#[gpui_kit::test]
fn all_undone_after_a_join_the_disk_is_as_the_other_tool_wrote_it(cx: &mut TestAppContext) {
    let (mut bench, folder, file) = nearer(cx);
    joins(&mut bench, &folder);
    for _ in 0..2 {
        bench.press("ctrl-z");
    }
    // Nothing is left to save.
    assert_eq!(unsaved(&bench, &folder), None);
    bench.press("ctrl-s");
    let theirs = format!("{NEARER}{FOURTH}");
    assert_eq!(fs::read_to_string(&file).unwrap(), theirs);
    assert_eq!(pivot(&bench, "crate_4"), Vec3::new(2.0, 0.0, 2.0));
}

#[gpui_kit::test]
fn the_other_tool_writes_again_after_an_undo(cx: &mut TestAppContext) {
    let (mut bench, folder, file) = nearer(cx);
    let [first, _] = joins(&mut bench, &folder);
    bench.press("ctrl-z");
    let more = "\n[[placed]]\nkey = \"yard/crate_1\"\nat = [-2.5, 0, 2]\n";
    bench.save(&file, &format!("{NEARER}{FOURTH}{more}"));
    let all = format!("{first}{FOURTH}{more}");
    bench.wait("all of it", |bench| {
        unsaved(bench, &folder).as_ref() == Some(&all)
    });
    bench.rests();
    bench.press("ctrl-s");
    assert_eq!(fs::read_to_string(&file).unwrap(), all);
}

#[gpui_kit::test]
fn an_undo_that_leads_to_a_piece_of_the_other_tool_asks(cx: &mut TestAppContext) {
    let (mut bench, folder, file) = nearer(cx);
    let mine = turns_third(&mut bench, &folder);
    // The fourth one is turned, and back.
    picks(&mut bench, SECOND + Vec3::X * 3.0);
    bench.press("r");
    bench.press("alt-r");
    assert_eq!(unsaved(&bench, &folder).as_ref(), Some(&mine));
    let theirs = format!("{NEARER}{FOURTH}");
    bench.save(&file, &theirs);
    bench.wait("what is said of both", |bench| {
        told(bench).as_deref() == Some(JOINED)
    });
    bench.rests();
    bench.press("ctrl-z");
    let asked = ASKED.replace("crate_2", "crate_4");
    assert_eq!(bench.label("places-moved"), asked);
    bench.press("ctrl-s");
    assert_eq!(fs::read_to_string(&file).unwrap(), theirs);
    bench.click("places-take");
    assert!(!bench.sees("places-moved"));
    bench.press("ctrl-s");
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        format!("{mine}{FOURTH}")
    );
}

#[gpui_kit::test]
fn an_answer_is_for_the_piece_that_both_placed_and_keeps_the_rest(cx: &mut TestAppContext) {
    let theirs = format!("{FARTHER}{FOURTH}");
    for (id, place) in [("places-mine", "1.5]\nturn = 15"), ("places-take", "2.5]")] {
        let (mut bench, folder, file) = nearer(cx);
        picks(&mut bench, SECOND + Vec3::Z * 0.5);
        bench.press("r");
        let first = unsaved(&bench, &folder).expect("it is turned");
        let mine = turns_third(&mut bench, &folder);
        bench.save(&file, &theirs);
        bench.rests();
        assert_eq!(bench.label("places-moved"), ASKED);
        assert_eq!(unsaved(&bench, &folder).as_ref(), Some(&mine));
        bench.click(id);
        assert!(!bench.sees("places-moved"));
        let both = unsaved(&bench, &folder).expect("the third one is not saved");
        assert!(both.contains(place), "{id}: {both}");
        for key in ["crate_2", "crate_3", "crate_4"] {
            assert_eq!(both.matches(key).count(), 1, "{id}: {both}");
        }

        // To take what is there is a gesture, which gives back what was here. To keep it is none.
        let kept = if id == "places-mine" { &first } else { &mine };
        let kept = format!("{kept}{FOURTH}");
        bench.press("ctrl-z");
        assert!(!bench.sees("places-moved"));
        assert_eq!(unsaved(&bench, &folder).as_ref(), Some(&kept), "{id}");
        bench.press("ctrl-s");
        assert_eq!(fs::read_to_string(&file).unwrap(), kept, "{id}");
        bench.press("ctrl-shift-z");
        bench.press("ctrl-s");
        assert_eq!(fs::read_to_string(&file).unwrap(), both, "{id}");
    }
}

#[gpui_kit::test]
fn what_is_given_up_while_it_is_asked_comes_back_with_the_other_tool(cx: &mut TestAppContext) {
    let (mut bench, folder, file) = nearer(cx);
    picks(&mut bench, SECOND + Vec3::Z * 0.5);
    bench.press("r");
    let mine = unsaved(&bench, &folder).expect("it is turned");
    bench.save(&file, &format!("{FARTHER}{FOURTH}"));
    bench.rests();
    assert_eq!(bench.label("places-moved"), ASKED);
    if !bench.sees("places-give-up") {
        bench.press("p");
    }
    bench.click("places-give-up");
    assert_eq!(unsaved(&bench, &folder), None);
    bench.press("ctrl-z");
    let both = format!("{mine}{FOURTH}");
    assert_eq!(unsaved(&bench, &folder), Some(both));
}

#[gpui_kit::test]
fn what_another_tool_writes_under_a_hand_waits_for_the_release(cx: &mut TestAppContext) {
    // With something that is not saved, and with nothing.
    for is_unsaved in [true, false] {
        for (theirs, is_asked) in [
            (FARTHER.to_owned(), true),
            (format!("{NEARER}{FOURTH}"), false),
        ] {
            let (mut bench, folder, file) = nearer(cx);
            if is_unsaved {
                turns_third(&mut bench, &folder);
            }
            let before = unsaved(&bench, &folder);
            let from = in_window(&bench, LID + Vec3::Z * 0.5);
            let to = in_window(&bench, LID + Vec3::Z);
            presses_at(&mut bench, from);
            goes_to(&mut bench, to);
            bench.save(&file, &theirs);
            bench.rests();
            assert!(!bench.sees("places-moved"));
            assert_ne!(told(&bench).as_deref(), Some(JOINED));
            assert_eq!(unsaved(&bench, &folder), before);

            lets_go(&mut bench, to);
            assert_eq!(bench.sees("places-moved"), is_asked);
            let text = unsaved(&bench, &folder).expect("it moved");
            if is_asked {
                assert_eq!(bench.label("places-moved"), ASKED);
                bench.press("ctrl-s");
                assert_eq!(fs::read_to_string(&file).unwrap(), theirs);
                bench.click("places-take");
                assert!(draft(&bench, &file).is_none_or(|text| text.contains("2.5]")));
                continue;
            }
            assert!(text.contains(FOURTH) && !text.contains("1.5]"), "{text}");
            assert_eq!(text.contains("crate_3"), is_unsaved);
            // One undo is that drag.
            bench.press("ctrl-z");
            let back = unsaved(&bench, &folder);
            let back = back.unwrap_or_else(|| fs::read_to_string(&file).unwrap());
            assert!(back.contains(FOURTH) && back.contains("1.5]"), "{back}");
        }
    }
}

#[gpui_kit::test]
fn a_piece_carried_by_the_one_that_is_held_is_asked_about_too(cx: &mut TestAppContext) {
    // The third crate is on the back of the second one.
    let third = "\n[[placed]]\nkey = \"yard/crate_3\"\nat = [-1, 0.8, 1]\n";
    let (mut bench, folder) = yard_with(Some(&format!("{NEARER}{third}")), cx);
    let file = folder.join("yard.placed.toml");
    enters(&mut bench);
    let free = Vec3::new(-1.0, 0.8, 1.75);
    let (from, to) = (
        in_window(&bench, free),
        in_window(&bench, free + Vec3::Z * 0.5),
    );
    presses_at(&mut bench, from);
    goes_to(&mut bench, to);
    let other = third.replace("[-1, 0.8, 1]", "[0.5, 0, 2.2]");
    bench.save(&file, &format!("{NEARER}{other}"));
    bench.rests();
    lets_go(&mut bench, to);
    assert_eq!(
        bench.label("places-moved"),
        ASKED.replace("crate_2", "crate_3")
    );
}

#[gpui_kit::test]
fn a_gesture_that_goes_on_over_a_join_is_not_one_step_with_it(cx: &mut TestAppContext) {
    // By a key that is held, then by a number that is stepped through.
    for is_key in [true, false] {
        let (mut bench, folder, file) = nearer(cx);
        picks(&mut bench, SECOND + Vec3::X * 1.5);
        let goes = |bench: &mut Bench, times: usize| match is_key {
            true => holds(bench, "right", times),
            false => {
                bench.library.update(&mut bench.cx, |library, cx| {
                    let to = 0.5 + times as f64 / 10.0;
                    let view = &library.view;
                    view.update(cx, |view, cx| view.steps_x("yard/crate_3", to, cx));
                });
                bench.settle();
            }
        };
        goes(&mut bench, 1);
        assert!(unsaved(&bench, &folder).is_some());
        bench.save(&file, &format!("{NEARER}{FOURTH}"));
        bench.wait("what is said of both", |bench| {
            told(bench).as_deref() == Some(JOINED)
        });
        bench.rests();
        let joined = unsaved(&bench, &folder);
        goes(&mut bench, 2);
        assert_ne!(unsaved(&bench, &folder), joined);
        bench.press("ctrl-z");
        assert_eq!(unsaved(&bench, &folder), joined, "by a key: {is_key}");
    }
}

#[gpui_kit::test]
fn a_key_that_is_held_while_it_is_asked_joins_once(cx: &mut TestAppContext) {
    let (mut bench, folder, file) = nearer(cx);
    picks(&mut bench, SECOND + Vec3::Z * 0.5);
    bench.press("r");
    bench.save(&file, FARTHER);
    bench.rests();
    assert_eq!(bench.label("places-moved"), ASKED);
    let count = |bench: &Bench| of_view(bench, ModelView::joins);
    picks(&mut bench, SECOND + Vec3::X * 1.5);
    let before = count(&bench);
    bench.press("right");
    assert_eq!(count(&bench), before + 1);
    holds(&mut bench, "right", 5);
    assert_eq!(count(&bench), before + 1);
    // The answer has all that the key did.
    let mine = unsaved(&bench, &folder);
    bench.click("places-mine");
    assert_eq!(count(&bench), before + 2);
    assert_eq!(unsaved(&bench, &folder), mine);
}

#[gpui_kit::test]
fn the_side_of_the_script_names_the_piece_that_is_asked_about(cx: &mut TestAppContext) {
    let (mut bench, folder, file) = nearer(cx);
    picks(&mut bench, SECOND + Vec3::Z * 0.5);
    bench.press("r");
    let mine = unsaved(&bench, &folder);
    bench.press("ctrl-e");
    bench.click("script-tabs-yard.placed.toml");
    assert_eq!(bench.label("script-over-line"), BY_HAND);
    assert!(!bench.sees("script-mine"));
    bench.save(&file, FARTHER);
    bench.rests();
    assert_eq!(bench.label("script-over-line"), ASKED);
    bench.click("script-mine");
    assert_eq!(bench.label("script-over-line"), BY_HAND);
    assert!(!bench.sees("script-mine"));
    assert_eq!(unsaved(&bench, &folder), mine);
}

#[gpui_kit::test]
fn a_press_after_a_release_that_was_not_heard_puts_the_piece_down(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    let (from, to) = (in_window(&bench, LID), in_window(&bench, LID + Vec3::Z));
    presses_at(&mut bench, from);
    goes_to(&mut bench, to);
    assert_eq!(unsaved(&bench, &folder), None);
    // At the very same place, as with a pen.
    presses_at(&mut bench, to);
    let text = unsaved(&bench, &folder).expect("it is where it was held");
    assert_near(only_place(&text).0, THERE);
    lets_go(&mut bench, to);
    assert_eq!(unsaved(&bench, &folder), Some(text));
}

#[gpui_kit::test]
fn places_found_again_at_the_next_start_are_joined_too(cx: &mut TestAppContext) {
    let (mut bench, folder) = yard_with(Some(NEARER), cx);
    enters(&mut bench);
    let mine = turns_third(&mut bench, &folder);
    bench.wait("the text on the disk", |bench| {
        kept_texts(&state_in(&bench.home)).len() == 1
    });
    let home = tempfile::tempdir().unwrap();
    copy_all(&bench.home.path().join("state"), &home.path().join("state"));
    // Another tool writes while no window is open.
    fs::write(folder.join("yard.placed.toml"), format!("{NEARER}{FOURTH}")).unwrap();
    let mut again = Bench::starts_scripts(home, &folder, cx);
    again.wait("the yard", |bench| bench.shown().as_deref() == Some("yard"));
    let both = format!("{mine}{FOURTH}");
    again.wait("both", |bench| {
        unsaved(bench, &folder).as_ref() == Some(&both)
    });
    again.rests();
    assert!(!again.sees("places-moved"));
}

#[gpui_kit::test]
fn the_ends_of_the_lines_are_those_of_the_file(cx: &mut TestAppContext) {
    let first = format!("\u{feff}{}", NEARER.replace('\n', "\r\n"));
    let (mut bench, folder) = yard_with(Some(&first), cx);
    enters(&mut bench);
    picks(&mut bench, SECOND + Vec3::Z * 0.5);
    bench.press("r");
    bench.press("ctrl-s");
    let written = fs::read_to_string(folder.join("yard.placed.toml")).unwrap();
    assert!(written.starts_with(first.trim_end()), "{written:?}");
    assert!(written.contains("turn = 15\r\n"), "{written:?}");
    assert_eq!(
        written.matches('\n').count(),
        written.matches("\r\n").count()
    );
    // And so they are once it is taken back.
    takes_back(&mut bench);
    let file = folder.join("yard.placed.toml");
    assert_eq!(fs::read_to_string(file).unwrap(), first);
}

#[gpui_kit::test]
fn a_text_that_its_script_would_refuse_is_not_made(cx: &mut TestAppContext) {
    let room = MOST_BYTES as usize - "version = 1\n# \n".len();
    let full = format!("version = 1\n# {}\n", "a".repeat(room));
    let (mut bench, folder) = yard_with(Some(&full), cx);
    enters(&mut bench);
    picks(&mut bench, SECOND);
    bench.press("r");
    assert_eq!(unsaved(&bench, &folder), None);
    assert_eq!(pivot(&bench, "crate_2"), SECOND);
    let said = told(&bench).expect("it is said");
    let why = "yard.placed.toml: the text would be larger than the 1,048,576 bytes allowed";
    assert_eq!(said, why);
}

#[gpui_kit::test]
fn a_key_held_all_the_way_round_is_no_step(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    drags_second(&mut bench, THERE);
    let moved = unsaved(&bench, &folder);
    bench.press("r");
    let turned = unsaved(&bench, &folder);
    assert_ne!(turned, moved);
    // Pressed again, and held until it is as it was.
    bench.press("r");
    for _ in 0..23 {
        bench.cx.simulate_event(KeyDownEvent {
            keystroke: Keystroke::parse("r").unwrap(),
            is_held: true,
            prefer_character_input: false,
        });
    }
    bench.settle();
    assert_eq!(unsaved(&bench, &folder), turned);
    // What is taken back is the turn of before.
    bench.press("ctrl-z");
    assert_eq!(unsaved(&bench, &folder), moved);
}

#[gpui_kit::test]
fn a_picture_of_reference_that_is_held_comes_before_the_pieces(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    let file = bench.home.path().join("gate.png");
    fs::write(&file, picture()).unwrap();
    bench.drops(&file);
    bench.click("reference-way-over");
    bench.click("reference-move");
    let looks = bench.looks();
    drags_second(&mut bench, THERE);
    assert_eq!(unsaved(&bench, &folder), None);
    assert_eq!(bench.looks(), looks);
    // Let go, the pieces are for the hand again.
    bench.click("reference-move");
    drags_second(&mut bench, THERE);
    assert!(unsaved(&bench, &folder).is_some());
}

#[gpui_kit::test]
fn a_piece_that_is_held_is_kept_as_its_tab_or_its_window_closes(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    let (from, to) = (in_window(&bench, LID), in_window(&bench, LID + Vec3::Z));
    presses_at(&mut bench, from);
    goes_to(&mut bench, to);
    bench.press("ctrl-w");
    let sentence = bench.read(|library| library.closing.sentence());
    assert!(
        sentence.starts_with("What was placed by hand"),
        "{sentence}"
    );
    let text = unsaved(&bench, &folder).expect("it is where it was held");
    assert_near(only_place(&text).0, THERE);
    bench.press("escape");
    lets_go(&mut bench, to);

    // Held again, as the window goes.
    let from = in_window(&bench, THERE + Vec3::Y * 0.8);
    let to = in_window(&bench, THERE + Vec3::new(1.0, 0.8, 0.0));
    presses_at(&mut bench, from);
    goes_to(&mut bench, to);
    let home = bench.close();
    let mut again = Bench::starts_scripts(home, &folder, cx);
    again.wait("the yard", |bench| bench.shown().as_deref() == Some("yard"));
    again.rests();
    let text = unsaved(&again, &folder).expect("it is where it was held");
    assert_near(only_place(&text).0, THERE + Vec3::X);
}
