//! What a review of the pieces that are put down, carried, lined up and repeated found: a run that comes at a bad
//! time, a piece that is given up over others that are not saved, and a hand that is somewhere else.

use gpui_kit::{KeyDownEvent, Keystroke, ScrollDelta, ScrollEvent};
use kassets_core::changes::Changes;

use super::super::again::{came, left};
use super::super::scripts::scripts;
use super::more::*;
use super::*;

/// Where the second crate goes, away from the middle of the picture.
const THERE: Vec3 = Vec3::new(-1.0, 0.0, 2.0);

/// A place on the slab with nothing before it.
const CORNER: Vec3 = Vec3::new(3.5, 0.0, 2.4);

const NEW: &str = "yard_crate.kasset";

/// Puts one more crate down, where it goes.
fn puts_down(bench: &mut Bench, there: Vec3) {
    chooses(bench, NEW);
    assert!(is_led(bench), "{}", told(bench));
    let at = in_window(bench, there);
    presses_at(bench, at);
    lets_go(bench, at);
    assert!(!is_led(bench));
}

/// Whether one more piece follows the pointer.
fn is_led(bench: &Bench) -> bool {
    of_view(bench, ModelView::has_new_piece)
}

fn picks(bench: &mut Bench, key: &str) {
    let target = Target::Object(key.to_owned());
    bench.library.update(&mut bench.cx, |library, cx| {
        library.view.update(cx, |view, cx| {
            let row = view.parts.tree().places()[&target];
            view.parts.choose_all(&[row]);
            cx.notify();
        });
    });
    bench.settle();
}

/// The key goes on, as when it is held.
pub(super) fn holds(bench: &mut Bench, key: &'static str, times: usize) {
    for _ in 0..times {
        bench.cx.simulate_event(KeyDownEvent {
            keystroke: Keystroke::parse(key).unwrap(),
            is_held: true,
            prefer_character_input: false,
        });
    }
    bench.settle();
}

fn has_part(bench: &Bench, name: &str) -> bool {
    of_view(bench, |view| {
        let read = view.shown().and_then(|shown| shown.read.as_ref());
        read.is_some_and(|read| read.model.parts.iter().any(|part| part.name == name))
    })
}

#[track_caller]
fn assert_runs(bench: &Bench) {
    let is_stale = of_view(bench, |view| view.wrong().is_some());
    assert!(!is_stale, "the script does not run");
}

/// Types another last letter on a line of the script, beside, and goes back to the parts.
fn types_in_script(bench: &mut Bench, line: usize, letter: &str) {
    // The side of the script opens on the one that places what is chosen.
    picks(bench, "yard/crate_2");
    bench.press("ctrl-e");
    bench.types_at(line, letter);
    bench.settle();
    bench.rests();
    bench.press("ctrl-e");
    bench.rests();
}

#[gpui_kit::test]
fn a_piece_given_up_over_others_not_saved_leaves_the_model(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    drags_second(&mut bench, THERE);
    let moved = unsaved(&bench, &folder);
    assert!(moved.is_some());
    for key in ["escape", "ctrl-z", "g"] {
        chooses(&mut bench, NEW);
        assert_eq!(crates_put_down(&bench).len(), 1);
        bench.press(key);
        bench.rests();
        assert!(
            !is_led(&bench) && crates_put_down(&bench).is_empty(),
            "{key}"
        );
        assert_eq!(unsaved(&bench, &folder), moved, "{key}");
    }
    assert_there(&bench, "crate_2", THERE);
}

#[gpui_kit::test]
fn a_piece_taken_back_over_others_not_saved_leaves_the_model(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    drags_second(&mut bench, THERE);
    let moved = unsaved(&bench, &folder);
    puts_down(&mut bench, CORNER);
    let both = unsaved(&bench, &folder);
    assert_ne!(both, moved);
    bench.press("ctrl-z");
    bench.rests();
    assert_eq!(unsaved(&bench, &folder), moved);
    assert!(crates_put_down(&bench).is_empty());
    // Done again, it is there again.
    bench.press("ctrl-shift-z");
    bench.wait("the piece", |bench| crates_put_down(bench).len() == 1);
    bench.rests();
    assert_eq!(unsaved(&bench, &folder), both);
}

#[gpui_kit::test]
fn a_piece_that_makes_the_run_fail_leaves_the_others_to_the_hand(cx: &mut TestAppContext) {
    let files = [
        ("yard.kasset", YARD),
        ("yard_crate.kasset", CRATE),
        ("yard_lamp.kasset", CRATE),
        ("yard_shed.kasset", SHED),
    ];
    let (mut bench, folder) = placing_in(&files, cx);
    drags_second(&mut bench, THERE);
    let moved = unsaved(&bench, &folder);
    chooses(&mut bench, "yard_lamp.kasset");
    assert!(is_led(&bench), "{}", told(&bench));
    // It fails once it is under the pointer: the piece of a model of before is not put down.
    bench.save(&folder.join("yard_lamp.kasset"), "return ka.nothing(");
    bench.wait("the failure", |bench| told(bench).contains("not put down"));
    assert!(!is_led(&bench));
    let said = told(&bench);
    assert!(said.starts_with("yard_lamp is not put down: "), "{said}");
    bench.rests();
    assert_runs(&bench);
    assert_eq!(unsaved(&bench, &folder), moved);
    picks(&mut bench, "yard/crate_2");
    bench.press("r");
    let turned = unsaved(&bench, &folder);
    assert_eq!(only_place(turned.as_deref().unwrap()).1, 15.0);
}

#[gpui_kit::test]
fn a_letter_typed_in_the_script_leaves_the_new_pieces(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    puts_down(&mut bench, CORNER);
    types_in_script(&mut bench, 4, ";");
    let script = folder.join("yard.kasset");
    assert!(of_view(&bench, |view| view.draft_of(&script).is_some()));
    assert_eq!(crates_put_down(&bench).len(), 1);
    // The line is in memory only.
    let typed = of_view(&bench, |view| {
        view.draft_of(&script).unwrap().text.to_string()
    });
    assert!(!typed.contains("placed"), "{typed}");
    drags_second(&mut bench, THERE);
    let text = unsaved(&bench, &folder).unwrap();
    assert_eq!(places(&text).len(), 2, "{text}");
}

#[gpui_kit::test]
fn a_text_without_a_sure_place_for_the_line_says_what_to_write(cx: &mut TestAppContext) {
    // Its last letter makes a key of it that may ask for places already.
    let yard = YARD.replacen("version = 1,\n", "version = 1,\nplaces\n= nil,\n", 1);
    let files = [
        ("yard.kasset", &*yard),
        ("yard_crate.kasset", CRATE),
        ("yard_shed.kasset", SHED),
    ];
    let (mut bench, folder) = placing_in(&files, cx);
    puts_down(&mut bench, CORNER);
    let text = unsaved(&bench, &folder);
    types_in_script(&mut bench, 5, "d");
    picks(&mut bench, "yard/crate_2");
    bench.press("r");
    let why = "it is not sure where yard.kasset is to ask for its places: write placed = \
               \"./yard.placed.toml\" in its ka.model first";
    assert_eq!(told(&bench), why);
    assert_eq!(unsaved(&bench, &folder), text);
}

#[gpui_kit::test]
fn a_piece_repeated_twice_goes_on_from_the_last(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    picks(&mut bench, "yard/crate_2");
    for count in [1, 2] {
        bench.press("ctrl-d");
        bench.wait("the run", |bench| crates_put_down(bench).len() == count);
        bench.rests();
    }
    let text = unsaved(&bench, &folder).expect("two more");
    let mut along: Vec<f64> = places(&text).iter().map(|(_, at, _)| at[0]).collect();
    along.sort_by(f64::total_cmp);
    assert_eq!(along, [-0.2, 0.6], "{text}");

    // What is chosen meanwhile stays chosen.
    bench.press("ctrl-d");
    picks(&mut bench, "yard/crate_4");
    bench.wait("the run", |bench| crates_put_down(bench).len() == 3);
    bench.rests();
    bench.press("r");
    let text = unsaved(&bench, &folder).unwrap();
    // A piece that is only turned is where its script puts it: its text has no place.
    let turn = |does: &Does| match does {
        Does::Moves(moved) => moved.turn,
        Does::Adds(added) => added.turn,
        Does::TakesAway { .. } => 0.0,
    };
    let read = read(&text).unwrap();
    let turned = read.pieces.iter().filter(|piece| turn(&piece.does) != 0.0);
    let turned: Vec<&str> = turned.map(|piece| piece.key.as_str()).collect();
    assert_eq!(turned, ["yard/crate_4"], "{text}");
}

#[gpui_kit::test]
fn two_copies_asked_while_the_first_is_made_are_two(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    picks(&mut bench, "yard/crate_2");
    // The window is given no answer of the loader between the two: the first copy is still being made.
    bench.press("ctrl-d");
    bench.tap("ctrl-d");
    assert_eq!(told(&bench), "");
    bench.wait("the first run", |bench| crates_put_down(bench).len() == 1);
    bench.rests();
    bench.wait("the second run", |bench| crates_put_down(bench).len() == 2);
    bench.rests();
    // The second goes on from the first, as two that are far apart do.
    let text = unsaved(&bench, &folder).expect("two more");
    let mut along: Vec<f64> = places(&text).iter().map(|(_, at, _)| at[0]).collect();
    along.sort_by(f64::total_cmp);
    assert_eq!(along, [-0.2, 0.6], "{text}");
}

#[gpui_kit::test]
fn a_run_under_the_pointer_takes_the_piece_again(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    chooses(&mut bench, NEW);
    let names = crates_put_down(&bench);
    let on_it = Vec3::new(0.5, 0.8, 1.0);
    let at = in_window(&bench, on_it);
    bench.cx.simulate_mouse_move(at, None, Modifiers::none());
    bench.cx.run_until_parked();
    assert_there(&bench, &names[0], on_it);
    // What it is on goes away, and the pointer does not move.
    let yard = YARD.replacen("for i = 1, 4", "for i = 1, 2", 1);
    bench.save(&folder.join("yard.kasset"), &yard);
    bench.wait("the run", |bench| {
        !has_part(bench, "crate_3") && is_led(bench)
    });
    bench.rests();
    let height = pivot(&bench, &names[0]).y;
    assert!(height.abs() < 0.01, "{height}");
    presses_at(&mut bench, at);
    lets_go(&mut bench, at);
    let text = unsaved(&bench, &folder).expect("it is put down");
    assert_eq!(places(&text)[0].1[1], 0.0, "{text}");
}

#[gpui_kit::test]
fn a_key_that_is_held_with_the_mouse_elsewhere_moves_nothing(cx: &mut TestAppContext) {
    let (mut bench, _) = placing(cx);
    chooses(&mut bench, NEW);
    let names = crates_put_down(&bench);
    let at = in_window(&bench, CORNER);
    bench.cx.simulate_mouse_move(at, None, Modifiers::none());
    bench.cx.run_until_parked();
    let before = pivot(&bench, &names[0]);
    // Over the bar.
    let picture = of_view(&bench, ModelView::picture);
    let over = point(picture.center().x, picture.top() - px(5.0));
    bench.cx.simulate_mouse_move(over, None, Modifiers::none());
    for held in [Modifiers::control(), Modifiers::alt(), Modifiers::none()] {
        bench.cx.simulate_modifiers_change(held);
        bench.settle();
        assert_eq!(pivot(&bench, &names[0]), before, "{held:?}");
    }
}

#[gpui_kit::test]
fn alt_frees_a_piece_without_a_move_of_the_pointer(cx: &mut TestAppContext) {
    let (mut bench, _) = placing(cx);
    let from = in_window(&bench, LID);
    let there = LID + Vec3::new(-1.5, 0.0, 1.4);
    let beside = in_window(&bench, there) + point(px(3.0), px(0.0));
    leads(&mut bench, from, beside, Modifiers::none());
    assert_eq!(pivot(&bench, "crate_2").x, -2.5);
    bench.cx.simulate_modifiers_change(Modifiers::alt());
    bench.settle();
    assert_ne!(pivot(&bench, "crate_2").x, -2.5);
    bench.cx.simulate_modifiers_change(Modifiers::none());
    bench.settle();
    assert_eq!(pivot(&bench, "crate_2").x, -2.5);
}

#[gpui_kit::test]
fn a_click_after_the_wheel_puts_it_under_the_pointer(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    chooses(&mut bench, NEW);
    let names = crates_put_down(&bench);
    let at = in_window(&bench, Vec3::new(-3.0, 0.0, 2.4));
    bench.cx.simulate_mouse_move(at, None, Modifiers::alt());
    bench.cx.run_until_parked();
    let distance = |bench: &Bench| {
        (bench.library).read_with(&bench.cx, |library, cx| {
            let view = library.view.read(cx);
            view.pose.seen(cx.background_executor().now()).0.distance
        })
    };
    let before = pivot(&bench, &names[0]);
    let far = distance(&bench);
    bench.cx.simulate_event(ScrollEvent {
        position: at,
        delta: ScrollDelta::Lines(point(0.0, 3.0)),
        ..ScrollEvent::default()
    });
    bench.settle();
    // The camera comes closer toward the pointer: what is under it stays there, the piece too.
    let near = distance(&bench);
    assert!(near < far, "{near} metres, as {far}");
    // The click comes where the pointer was already, with Alt still held.
    (bench.cx).simulate_mouse_down(at, MouseButton::Left, Modifiers::alt());
    bench.cx.run_until_parked();
    (bench.cx).simulate_mouse_up(at, MouseButton::Left, Modifiers::alt());
    bench.cx.run_until_parked();
    // Where it is put down, before the panel that comes for it slides the picture.
    let there = pivot(&bench, &names[0]);
    let (eye, way) = of_view(&bench, |view| view.line_at(at)).expect("a line");
    let under = eye + way * (-eye.y / way.y);
    let away = in_window(&bench, there) - at;
    let away = f32::from(away.x).hypot(f32::from(away.y));
    let text = unsaved(&bench, &folder).unwrap_or_default();
    let said = format!("{there}, as {before}; the picture has {under} under the pointer: {text}");
    assert!(
        there.distance(under) < 0.01 && away < 2.0,
        "{away} pixels aside: {said}"
    );
    bench.settle();
    assert!(unsaved(&bench, &folder).is_some());
}

#[gpui_kit::test]
fn a_long_list_has_room_for_the_files_and_no_export(cx: &mut TestAppContext) {
    let names: Vec<String> = (0..64)
        .map(|rank| format!("crate_{rank:02}.kasset"))
        .collect();
    let mut files = vec![("a_yard.kasset", CRATE)];
    files.extend(names.iter().map(|name| (&**name, CRATE)));
    let (mut bench, folder) = placing_in(&files, cx);
    // One that is known to be exported is under its script, though it was looked at.
    bench.click("export-pill");
    bench.click("export-do");
    bench.is_done();
    let export = folder.join("a_yard.glb");
    let file = folder.join("z_chair.glb");
    fs::copy(demo().join("chair.glb"), &file).unwrap();
    let mut both = came(&export);
    both.added.insert(file.clone());
    // The record of the export came with it.
    both.exports = true;
    bench.changed(&both);
    let is_known = |bench: &Bench| {
        bench.read(|library| library.rows.is_export(&export) && library.rows.find(&file).is_some())
    };
    bench.wait("the two files", is_known);
    bench.library.update(&mut bench.cx, |library, _| {
        let row = library.rows.find(&export).unwrap().clone();
        library.guests.look_at(&row);
    });
    bench.click("put-down-open");
    let offered = of_view(&bench, ModelView::offered_to_put);
    assert_eq!(offered.len(), 60);
    let has = |name: &str| offered.iter().any(|file| **file == *name);
    assert!(has("z_chair.glb") && has("crate_00.kasset"), "{offered:?}");
    assert!(!has("a_yard.glb") && !has("a_yard.kasset"), "{offered:?}");
}

#[gpui_kit::test]
fn the_small_pictures_are_without_the_piece_under_the_pointer(cx: &mut TestAppContext) {
    let (mut bench, _) = placing(cx);
    // Whether what is shown is what a small picture is to have.
    let is_as_placed = |bench: &Bench| {
        of_view(bench, |view| {
            let file = view.shown().expect("a model").file.clone();
            // None without a card to draw with.
            if let Some(seen) = view.sitter(&file).and_then(|sitter| sitter.seen) {
                assert_eq!(seen.is_for(&Changes::default()), view.is_made_as_placed());
            }
            view.is_made_as_placed()
        })
    };
    assert!(is_as_placed(&bench));
    chooses(&mut bench, NEW);
    assert!(!is_as_placed(&bench));
    bench.press("escape");
    bench.rests();
    assert!(is_as_placed(&bench));
}

#[gpui_kit::test]
fn enter_that_is_still_held_does_not_put_it_down(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    chooses(&mut bench, NEW);
    holds(&mut bench, "enter", 3);
    assert!(is_led(&bench));
    assert_eq!(unsaved(&bench, &folder), None);
    bench.press("enter");
    assert!(unsaved(&bench, &folder).is_some());
}

/// Holds the second crate by its lid, away from its place, with the button down. Where the pointer is.
fn holds_second(bench: &mut Bench) -> Point<Pixels> {
    let from = in_window(bench, LID);
    let to = in_window(bench, LID + THERE - SECOND);
    presses_at(bench, from);
    goes_to(bench, to);
    assert!(pivot(bench, "crate_2").distance(SECOND) > 0.5);
    to
}

/// The button is let go after Escape: the crate is where it was, nothing is written, and the mode is on.
#[track_caller]
fn assert_given_back(bench: &mut Bench, folder: &Path, at: Point<Pixels>) {
    goes_to(bench, at + point(px(30.0), px(0.0)));
    lets_go(bench, at + point(px(30.0), px(0.0)));
    assert_eq!(pivot(bench, "crate_2"), SECOND);
    assert_eq!(unsaved(bench, folder), None);
    assert!(of_view(bench, |view| view.is_ready_to_place()));
    // It is no step of the history either.
    bench.press("ctrl-shift-z");
    assert_eq!(unsaved(bench, folder), None);
}

#[gpui_kit::test]
fn escape_gives_a_piece_back_though_a_keyboard_comes_under_the_button(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    let at = holds_second(&mut bench);
    // What the window hears then: the pointer where it was, and no button.
    bench.cx.simulate_mouse_move(at, None, Modifiers::none());
    bench.cx.run_until_parked();
    assert_eq!(unsaved(&bench, &folder), None);
    bench.press("escape");
    assert_given_back(&mut bench, &folder, at);
}

#[gpui_kit::test]
fn escape_that_is_still_held_gives_a_piece_back_and_stays_in_the_mode(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    let at = holds_second(&mut bench);
    bench.press("escape");
    holds(&mut bench, "escape", 3);
    assert_given_back(&mut bench, &folder, at);
    // Pressed once more, it leaves it.
    bench.press("escape");
    assert!(!of_view(&bench, |view| view.is_ready_to_place()));
}

#[gpui_kit::test]
fn a_button_let_go_unheard_puts_the_piece_down_at_the_next_move(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    let at = holds_second(&mut bench);
    let aside = at + point(px(5.0), px(0.0));
    bench.cx.simulate_mouse_move(aside, None, Modifiers::none());
    bench.settle();
    assert!(unsaved(&bench, &folder).is_some());
}

#[gpui_kit::test]
fn ctrl_turns_the_light_while_the_pieces_are_made_ready(cx: &mut TestAppContext) {
    let (mut bench, _) = yard_with(None, cx);
    let light = bench.looks().1;
    let from = in_window(&bench, LID);
    // Nothing is made away from the window before the press.
    bench.cx.update(|window, cx| window.press("g", cx));
    let held = Modifiers::control();
    (bench.cx).simulate_mouse_down(from, MouseButton::Left, held);
    assert_eq!(told(&bench), "");
    let to = from + point(px(80.0), px(0.0));
    bench.cx.simulate_mouse_move(to, MouseButton::Left, held);
    bench.cx.simulate_mouse_up(to, MouseButton::Left, held);
    bench.settle();
    assert_ne!(bench.looks().1, light);
}

#[gpui_kit::test]
fn ctrl_d_while_the_pieces_are_made_ready_says_so(cx: &mut TestAppContext) {
    let (mut bench, _) = yard_with(None, cx);
    // Nothing is made away from the window before the key, and a click would choose nothing.
    bench.cx.update(|window, cx| window.press("g", cx));
    bench.cx.update(|window, cx| window.press("ctrl-d", cx));
    assert_eq!(told(&bench), "The pieces are being made ready.");
}

#[gpui_kit::test]
fn the_panel_makes_nothing_for_pieces_that_no_hand_placed(cx: &mut TestAppContext) {
    let (mut bench, _) = yard_with(None, cx);
    picks(&mut bench, "yard/crate_2");
    // With its panel, and without.
    bench.press("p");
    assert!(!of_view(&bench, ModelView::has_placer));
}

#[gpui_kit::test]
fn a_piece_that_the_script_does_not_ask_for_says_so(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    chooses(&mut bench, NEW);
    assert!(is_led(&bench), "{}", told(&bench));
    let unsure = YARD
        .replacen("return ka.model({", "local said = {", 1)
        .replacen("end,\n})", "end,\n}\nreturn ka.model(said)", 1);
    bench.save(&folder.join("yard.kasset"), &unsure);
    bench.wait("the run", |bench| told(bench).contains("not put down"));
    let why = "yard_crate is not put down: it is not sure where yard.kasset is to ask for its places: write \
               placed = \"./yard.placed.toml\" in its ka.model first";
    assert_eq!(told(&bench), why);
    assert_eq!(unsaved(&bench, &folder), None);
}

#[gpui_kit::test]
fn a_model_that_holds_no_piece_of_its_own_says_why(cx: &mut TestAppContext) {
    let given_back = "\
local shed = require('./yard_shed.kasset')
return ka.model({
version = 1,
make = function()
return shed:make()
end,
})
";
    let files = [
        ("yard.kasset", given_back),
        ("yard_crate.kasset", CRATE),
        ("yard_shed.kasset", SHED),
    ];
    let (mut bench, folder) = placing_in(&files, cx);
    chooses(&mut bench, NEW);
    // It is known once the model is judged, which comes after its picture.
    bench.wait("why", |bench| told(bench).contains("not put down"));
    let said = told(&bench);
    assert!(said.contains("is a model that is placed"), "{said}");
    assert_eq!(unsaved(&bench, &folder), None);
}

#[gpui_kit::test]
fn ctrl_and_an_arrow_move_a_piece_alone(cx: &mut TestAppContext) {
    let (mut bench, folder) = piles(cx);
    picks(&mut bench, "yard/low");
    for (key, far) in [("ctrl-right", 0.1), ("ctrl-alt-up", 0.01)] {
        bench.press(key);
        let text = unsaved(&bench, &folder).expect("it moved");
        let all = places(&text);
        assert!(all.len() == 1 && all[0].0 == "low", "{text}");
        let [x, _, z] = all[0].1;
        assert!((x.hypot(z) - far).abs() < 1e-9, "{text}");
        assert_there(&bench, "middle", Vec3::Y * 0.8);
        // It still rests on it.
        assert_eq!(told(&bench), "");
        bench.press("ctrl-z");
    }
    // Held with the pile, then alone: the pile stays where the first one left it.
    bench.press("right");
    holds(&mut bench, "ctrl-right", 1);
    let text = unsaved(&bench, &folder).unwrap();
    let far = |name: &str| {
        let all = places(&text);
        let (_, [x, _, z], _) = all.into_iter().find(|it| it.0 == name).unwrap();
        x.hypot(z)
    };
    assert!(
        (far("low") - 0.2).abs() < 1e-9 && (far("high") - 0.1).abs() < 1e-9,
        "{text}"
    );
}

#[gpui_kit::test]
fn a_key_that_is_held_looks_once_at_what_stands_on_a_piece(cx: &mut TestAppContext) {
    let (mut bench, folder) = piles(cx);
    picks(&mut bench, "yard/low");
    let loads = |bench: &Bench| of_view(bench, ModelView::loads);
    let before = loads(&bench);
    bench.press("right");
    holds(&mut bench, "right", 4);
    assert_eq!(loads(&bench), before + 1);
    let text = unsaved(&bench, &folder).expect("they moved");
    let all = places(&text);
    assert_eq!(all.len(), 3, "{text}");
    for (_, [x, _, z], _) in &all {
        assert!((x.hypot(*z) - 0.5).abs() < 1e-9, "{text}");
    }
    // It is one step, and all the way round is none.
    bench.press("ctrl-z");
    assert_eq!(unsaved(&bench, &folder), None);
    bench.press("r");
    holds(&mut bench, "r", 23);
    assert_eq!(loads(&bench), before + 2);
    assert_eq!(unsaved(&bench, &folder), None);
    assert_there(&bench, "high", Vec3::Y * 1.6);
}

#[gpui_kit::test]
fn a_number_that_is_stepped_through_takes_the_pile_in_one_step(cx: &mut TestAppContext) {
    let (mut bench, folder) = piles(cx);
    picks(&mut bench, "yard/low");
    let before = of_view(&bench, ModelView::loads);
    let steps = |bench: &mut Bench, to: &[f64]| {
        for to in to {
            bench.library.update(&mut bench.cx, |library, cx| {
                library
                    .view
                    .update(cx, |view, cx| view.steps_x("yard/low", *to, cx));
            });
            bench.settle();
        }
    };
    steps(&mut bench, &[0.01, 0.02, 0.03]);
    assert_eq!(of_view(&bench, ModelView::loads), before + 1);
    let text = unsaved(&bench, &folder).expect("they moved");
    let along: Vec<f64> = places(&text).iter().map(|(_, at, _)| at[0]).collect();
    assert_eq!(along, [0.03; 3], "{text}");
    steps(&mut bench, &[0.02, 0.0]);
    assert_eq!(unsaved(&bench, &folder), None);
}

#[gpui_kit::test]
fn a_pile_whose_riders_have_places_is_taken_back_whole(cx: &mut TestAppContext) {
    let (mut bench, folder) = piles(cx);
    // One that the script places, moved by a hand already, then one that a hand put down on it.
    picks(&mut bench, "yard/high");
    bench.press("alt-right");
    puts_down(&mut bench, Vec3::new(0.0, 2.4, 0.0));
    let names = crates_put_down(&bench);
    let before = unsaved(&bench, &folder).expect("two places");
    let top = pivot(&bench, &names[0]);
    assert!((top.y - 2.4).abs() < 0.01, "{top}");

    picks(&mut bench, "yard/low");
    bench.press("pageup");
    let after = unsaved(&bench, &folder).unwrap();
    assert_eq!(places(&after).len(), 4, "{after}");
    assert_there(&bench, &names[0], top + Vec3::Y * 0.1);
    for _ in 0..2 {
        bench.press("ctrl-z");
        assert_eq!(unsaved(&bench, &folder).as_deref(), Some(&*before));
        assert_there(&bench, &names[0], top);
        bench.press("ctrl-shift-z");
        assert_eq!(unsaved(&bench, &folder).as_deref(), Some(&*after));
        assert_there(&bench, &names[0], top + Vec3::Y * 0.1);
    }
}

/// Repeats the only crate of a group that is put this way, against it along X of the model.
fn repeats_in_a_group(way: &str, cx: &mut TestAppContext) {
    let yard = format!(
        "local crate = require('./yard_crate.kasset')\n\
         return ka.model({{ version = 1, make = function()\n\
         return ka.part('yard', {{\n\
         ka.part('slab', {{ ka.box(10, 0.1, 8):move(0, -0.05, 0) }}),\n\
         ka.part('row', {{ crate:make():named('one') }}){way},\n\
         }})\n\
         end }})\n"
    );
    let files = [("yard.kasset", &*yard), ("yard_crate.kasset", CRATE)];
    let (mut bench, _) = placing_in(&files, cx);
    picks(&mut bench, "yard/row/one");
    bench.press("ctrl-d");
    bench.wait("the run", |bench| crates_put_down(bench).len() == 1);
    bench.rests();
    let names = crates_put_down(&bench);
    assert_there(&bench, &names[0], Vec3::X * 0.8);
}

#[gpui_kit::test]
fn a_piece_of_a_turned_group_is_repeated_along_the_model(cx: &mut TestAppContext) {
    repeats_in_a_group(":turn('y', 90)", cx);
}

#[gpui_kit::test]
fn a_piece_in_a_mirror_is_repeated_along_the_model(cx: &mut TestAppContext) {
    repeats_in_a_group(":mirror('x')", cx);
}

#[gpui_kit::test]
fn a_folder_under_its_project_puts_down_its_models(cx: &mut TestAppContext) {
    let files = [
        ("kassets.toml", ""),
        ("site/yard.kasset", YARD),
        ("site/yard_crate.kasset", CRATE),
        ("site/yard_shed.kasset", SHED),
    ];
    let (mut bench, folder) = scripts(&files, cx);
    let site = folder.join("site");
    bench.open(&site);
    bench.wait("the question", Bench::is_asked_to_run);
    bench.settle();
    bench.click("run-scripts");
    bench.wait("the yard", |bench| bench.shown().as_deref() == Some("yard"));
    bench.resize(1500.0, 1200.0);
    bench.press("enter");
    bench.rests();
    enters(&mut bench);
    puts_down(&mut bench, CORNER);
    let text = unsaved(&bench, &site).expect("it is put down");
    assert!(text.contains("model = \"./yard_crate.kasset\""), "{text}");
    bench.press("ctrl-s");
    assert_eq!(
        fs::read_to_string(site.join("yard.placed.toml")).unwrap(),
        text
    );
}

#[gpui_kit::test]
fn a_tab_that_is_left_gives_the_piece_up(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    chooses(&mut bench, NEW);
    assert!(is_led(&bench));
    bench.press("ctrl-tab");
    bench.rests();
    assert!(!is_led(&bench));
    bench.press("ctrl-tab");
    bench.wait("the yard", |bench| bench.shown().as_deref() == Some("yard"));
    bench.rests();
    assert!(!is_led(&bench) && crates_put_down(&bench).is_empty());
    assert_eq!(unsaved(&bench, &folder), None);

    if !bench.sees("put-down-open") {
        bench.press("g");
    }
    chooses(&mut bench, NEW);
    assert!(is_led(&bench));
    // Nothing is asked: nobody put it down.
    bench.press("ctrl-w");
    bench.is_done();
    assert!(bench.tabs().0.is_empty());
    assert!(!is_led(&bench) && !folder.join("yard.placed.toml").exists());
}

#[gpui_kit::test]
fn a_model_that_cannot_be_read_is_not_put_down(cx: &mut TestAppContext) {
    let lamp = "yard_lamp.kasset";
    let files = [
        ("yard.kasset", YARD),
        ("yard_crate.kasset", CRATE),
        (lamp, CRATE),
        ("yard_shed.kasset", SHED),
    ];
    let (mut bench, folder) = placing_in(&files, cx);
    let before = reading(&bench);
    let file = folder.join(lamp);
    // Not told to the window: it still offers it.
    fs::write(&file, "return ka.nothing(").unwrap();
    chooses(&mut bench, lamp);
    let said = told(&bench);
    assert!(said.starts_with("yard_lamp is not put down: "), "{said}");
    fs::remove_file(&file).unwrap();
    chooses(&mut bench, lamp);
    let said = told(&bench);
    assert!(said.starts_with("yard_lamp is not put down: "), "{said}");
    assert_eq!((reading(&bench), unsaved(&bench, &folder)), (before, None));
}

#[gpui_kit::test]
fn the_last_model_that_is_chosen_is_the_one_that_comes(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    bench.click("put-down-open");
    bench.click("put-down-yard_shed.kasset");
    chooses(&mut bench, NEW);
    assert!(is_led(&bench), "{}", told(&bench));
    bench.press("enter");
    let text = unsaved(&bench, &folder).expect("it is put down");
    assert_eq!(places(&text).len(), 1);
    assert!(
        text.contains("yard_crate.kasset") && !text.contains("yard_shed"),
        "{text}"
    );
}

/// Whether the list of `Put down` offers this file.
fn is_offered(bench: &Bench, file: &str) -> bool {
    let offered = of_view(bench, ModelView::offered_to_put);
    offered.iter().any(|offered| **offered == *file)
}

#[gpui_kit::test]
fn a_model_that_is_gone_is_no_longer_offered_to_put_down(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    let file = folder.join(NEW);
    // It was looked at: the list holds what it was then.
    bench.library.update(&mut bench.cx, |library, _| {
        let row = library.rows.find(&file).expect("a row").clone();
        library.guests.look_at(&row);
    });
    bench.click("put-down-open");
    assert!(is_offered(&bench, NEW));
    fs::remove_file(&file).unwrap();
    bench.changed(&left(&file));
    bench.pass(100);
    assert!(!is_offered(&bench, NEW), "offered while it is waited for");
    bench.wait_for_the_absent();
    assert!(!is_offered(&bench, NEW), "offered after it left the list");
    assert!(is_offered(&bench, "yard_shed.kasset"));
}

#[gpui_kit::test]
fn a_model_gone_as_it_is_chosen_is_said_by_its_name(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    let before = reading(&bench);
    // Not told to the window: it still offers it.
    fs::remove_file(folder.join(NEW)).unwrap();
    chooses(&mut bench, NEW);
    let said = told(&bench);
    assert_eq!(said, "yard_crate is not put down: it is not there any more");
    assert_eq!((reading(&bench), unsaved(&bench, &folder)), (before, None));
}

#[gpui_kit::test]
#[ignore = "the kit lights the first name that has the letter, begun or not: until it ranks them, this is red"]
fn a_letter_goes_first_to_a_name_that_begins_with_it(cx: &mut TestAppContext) {
    // `yard_zone` comes first, and has a `z` inside; the fillers have none.
    let fillers: Vec<String> = (0..10)
        .map(|rank| format!("yb_pillar_{rank:02}.kasset"))
        .collect();
    let mut files = vec![
        ("yard.kasset", YARD),
        ("yard_crate.kasset", CRATE),
        ("yard_shed.kasset", SHED),
        ("yard_zone.kasset", CRATE),
        ("z_post.kasset", CRATE),
    ];
    files.extend(fillers.iter().map(|name| (&**name, CRATE)));
    let (mut bench, folder) = placing_in(&files, cx);
    bench.click("put-down-open");
    bench.write("z");
    bench.press("enter");
    bench.wait("the piece", |bench| {
        of_view(bench, ModelView::has_new_piece)
    });
    bench.press("enter");
    let text = unsaved(&bench, &folder).expect("it is put down");
    assert!(
        text.contains("z_post.kasset") && !text.contains("yard_zone"),
        "{text}"
    );
}
