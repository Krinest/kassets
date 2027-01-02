//! All that a hand does in the mode `Place`, by a person who has no mouse.

use super::more::*;
use super::said::tabs_to;
use super::several::picked;
use super::*;

/// Gives the keyboard to the list of the panel, and chooses its last row.
fn chooses_the_last(bench: &mut Bench) {
    if bench.sees("parts-panel") {
        bench.press("p");
    }
    bench.press("p");
    bench.press("end");
    assert_eq!(picked(bench), ["crate_4"]);
}

fn is_placing(bench: &Bench) -> bool {
    of_view(bench, ModelView::is_ready_to_place)
}

/// How far apart two places are on the ground.
fn aside(one: Vec3, other: Vec3) -> f32 {
    (one - other).with_y(0.0).length()
}

#[gpui_kit::test]
fn the_keyboard_goes_from_the_list_to_the_piece_that_it_chose(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    chooses_the_last(&mut bench);
    bench.press("escape");
    assert!(is_placing(&bench), "Escape left the mode with the list");
    bench.press("right");
    let text = unsaved(&bench, &folder).expect("it moved");
    assert_eq!(places(&text)[0].0, "crate_4");
    assert_eq!(picked(&bench), ["crate_4"]);
    bench.press("escape");
    assert!(!is_placing(&bench));
}

#[gpui_kit::test]
fn the_keyboard_comes_back_from_the_numbers_of_a_piece(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    chooses_the_last(&mut bench);
    let is_in_a_number = (0..50).any(|_| {
        bench.tap("tab");
        let library = &bench.library;
        (bench.cx).update(|window, cx| library.read(cx).view.read(cx).is_typed(window, cx))
    });
    assert!(is_in_a_number, "Tab never goes to a number");
    // To the list, then to the picture.
    bench.press("escape");
    bench.press("escape");
    assert!(is_placing(&bench));
    bench.press("right");
    let text = unsaved(&bench, &folder).expect("it moved");
    assert_eq!(places(&text)[0].0, "crate_4");
}

#[gpui_kit::test]
fn a_piece_is_given_back_repeated_and_given_up_by_the_keyboard(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    chooses_the_last(&mut bench);
    bench.press("escape");
    // Twice: once the button is gone, the keys are for the picture again.
    for _ in 0..2 {
        bench.press("right");
        assert!(unsaved(&bench, &folder).is_some());
        tabs_to(&mut bench, "place-as-script");
        bench.press("enter");
        assert_eq!(unsaved(&bench, &folder), None);
    }
    bench.press("delete");
    assert!(unsaved(&bench, &folder).is_some());
    tabs_to(&mut bench, "place-back");
    bench.press("enter");
    assert_eq!(unsaved(&bench, &folder), None);

    tabs_to(&mut bench, "repeat-z");
    bench.press("enter");
    let text = unsaved(&bench, &folder).expect("three more");
    assert_eq!(places(&text).len(), 3, "{text}");
    bench.wait("the run", |bench| crates_put_down(bench).len() == 3);
    bench.rests();
    tabs_to(&mut bench, "places-give-up");
    bench.press("enter");
    assert_eq!(unsaved(&bench, &folder), None);
}

#[gpui_kit::test]
fn a_letter_typed_in_the_list_of_put_down_is_for_the_list(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    chooses_the_last(&mut bench);
    bench.press("escape");
    tabs_to(&mut bench, "put-down-open");
    bench.press("enter");
    // The list of the yard is short: it has no field to type in.
    assert!(bench.sees("put-down-menu"));
    bench.press("r");
    assert_eq!(unsaved(&bench, &folder), None, "R turned the piece");
    bench.press("c");
    assert!(!bench.sees("category-menu"), "C opened the categories");
    assert!(bench.sees("put-down-menu"));
    // Closed, they are for the view again.
    bench.press("escape");
    bench.press("r");
    assert!(unsaved(&bench, &folder).is_some());
}

#[gpui_kit::test]
fn a_letter_typed_in_a_long_list_of_put_down_goes_in_its_field(cx: &mut TestAppContext) {
    let names: Vec<String> = (0..10)
        .map(|rank| format!("z_crate_{rank:02}.kasset"))
        .collect();
    // After the yard in the list, which shows its first model.
    let mut files = vec![
        ("yard.kasset", YARD),
        ("yard_crate.kasset", CRATE),
        ("yard_shed.kasset", SHED),
    ];
    files.extend(names.iter().map(|name| (&**name, CRATE)));
    let (mut bench, folder) = placing_in(&files, cx);
    bench.click("put-down-open");
    assert!(bench.sees("put-down-z_crate_00.kasset"));
    // The list is long: it has a field, which the letters go in.
    bench.write("sh");
    assert!(
        !bench.sees("put-down-z_crate_00.kasset"),
        "the letters were not searched"
    );
    assert_eq!(unsaved(&bench, &folder), None);
}

#[gpui_kit::test]
fn a_letter_typed_in_a_short_list_of_put_down_goes_to_a_name(cx: &mut TestAppContext) {
    let files = [
        ("yard.kasset", YARD),
        ("yard_crate.kasset", CRATE),
        ("yard_shed.kasset", SHED),
        ("z_barrel.kasset", CRATE),
        ("z_post.kasset", CRATE),
    ];
    let (mut bench, folder) = placing_in(&files, cx);
    bench.click("put-down-open");
    // The list is short: it has no field.
    bench.write("z_p");
    bench.press("enter");
    bench.wait("the piece", |bench| {
        of_view(bench, ModelView::has_new_piece)
    });
    bench.press("enter");
    let written = || unsaved(&bench, &folder).is_some_and(|text| text.contains("z_post"));
    assert!(written(), "{:?}", unsaved(&bench, &folder));
}

#[gpui_kit::test]
fn a_new_piece_is_moved_by_the_arrows_and_put_down_there(cx: &mut TestAppContext) {
    let (mut bench, folder) = piles(cx);
    tabs_to(&mut bench, "put-down-open");
    for key in ["enter", "down", "enter"] {
        bench.press(key);
    }
    bench.wait("the piece", |bench| {
        of_view(bench, ModelView::has_new_piece)
    });
    bench.settle();
    let name = crates_put_down(&bench).remove(0);
    for (key, far) in [("right", 0.1), ("alt-down", 0.01), ("ctrl-right", 0.1)] {
        let before = pivot(&bench, &name);
        bench.press(key);
        let moved = aside(pivot(&bench, &name), before);
        assert!((moved - far).abs() < 2e-3, "{key}: {moved} m");
    }
    // It stays there when the camera moves, and when Alt is let go: no pointer has it.
    let there = pivot(&bench, &name);
    bench.press("6");
    for held in [Modifiers::alt(), Modifiers::none()] {
        bench.cx.simulate_modifiers_change(held);
        bench.settle();
    }
    assert_eq!(pivot(&bench, &name), there);
    assert_eq!(unsaved(&bench, &folder), None);

    bench.press("enter");
    assert!(!of_view(&bench, ModelView::has_new_piece));
    let text = unsaved(&bench, &folder).expect("it is put down");
    let all = places(&text);
    assert_eq!(all.len(), 1, "{text}");
    assert_near(all[0].1, there);
    // It is chosen, and the same keys go on.
    bench.press("right");
    let moved = aside(pivot(&bench, &name), there);
    assert!((moved - 0.1).abs() < 2e-3, "{moved} m");
}

#[gpui_kit::test]
fn a_new_piece_that_the_arrows_moved_is_given_up_by_escape(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    chooses(&mut bench, "yard_crate.kasset");
    bench.press("right");
    bench.press("escape");
    bench.rests();
    assert!(!of_view(&bench, ModelView::has_new_piece) && is_placing(&bench));
    assert!(crates_put_down(&bench).is_empty());
    assert_eq!(unsaved(&bench, &folder), None);
}

#[gpui_kit::test]
fn a_run_leaves_a_new_piece_where_the_arrows_put_it(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    chooses(&mut bench, "yard_crate.kasset");
    let name = crates_put_down(&bench).remove(0);
    for _ in 0..3 {
        bench.press("right");
    }
    let (there, ran) = (pivot(&bench, &name), reading(&bench));
    let yard = YARD.replacen("for i = 1, 4", "for i = 1, 3", 1);
    bench.save(&folder.join("yard.kasset"), &yard);
    bench.wait("the run", |bench| {
        reading(bench) != ran && of_view(bench, ModelView::has_new_piece)
    });
    bench.rests();
    let away = aside(pivot(&bench, &name), there);
    assert!(away < 2e-3, "{away} m aside");
}

/// The turn that a text gives to a piece that it moves.
fn turn_in(text: &str, key: &str) -> Option<f64> {
    let read = read(text).ok()?;
    let piece = read.pieces.iter().find(|piece| &*piece.key == key)?;
    match &piece.does {
        Does::Moves(moved) => Some(moved.turn),
        _ => None,
    }
}

#[gpui_kit::test]
fn g_in_a_tab_is_place_wherever_the_keyboard_is(cx: &mut TestAppContext) {
    let (mut bench, _) = yard_with(None, cx);
    // The stops of Tab in the bar and in the line: the star and the panel have no stop, F and P are theirs.
    for id in ["place-mode", "bar-more", "export-pill"] {
        tabs_to(&mut bench, id);
        bench.press("g");
        assert!(is_placing(&bench), "G on {id}");
        bench.press("g");
        assert!(!is_placing(&bench), "G again on {id}");
    }
    // Never in a field: the text of the script takes the letter.
    bench.press("ctrl-e");
    assert!(bench.is_typed());
    bench.press("g");
    assert!(!is_placing(&bench));
}

#[gpui_kit::test]
fn g_in_the_library_is_still_the_grid(cx: &mut TestAppContext) {
    let (mut bench, _) = yard_with(None, cx);
    // The grid needs pictures, which the library of this bench has not: it is given the one they give.
    let with_grid = |library: &mut Library, _: &mut Context<Library>| {
        library.widths = crate::window::widths::Widths::new(true);
    };
    bench.library.update(&mut bench.cx, with_grid);
    bench.press("ctrl-tab");
    assert_eq!(bench.tabs().1, 0);
    let is_grid = |bench: &Bench| bench.read(|library| library.widths.is_grid());
    bench.press("g");
    assert!(is_grid(&bench) && !is_placing(&bench));
    bench.press("g");
    assert!(!is_grid(&bench));
}

#[gpui_kit::test]
fn r_while_the_pieces_are_made_ready_turns_once_they_are(cx: &mut TestAppContext) {
    // A yard that takes a while to make: its run still goes on when R is pressed.
    let slow = YARD.replace(
        "make = function()\n",
        "make = function()\nfor _ = 1, 1e7 do end\n",
    );
    let files = [
        ("yard.kasset", &*slow),
        ("yard_crate.kasset", CRATE),
        ("yard_shed.kasset", SHED),
    ];
    let (mut bench, folder) = placing_in(&files, cx);
    super::several::picks_all(&mut bench, &["yard/crate_2"]);
    // One more beside it: only a run makes it.
    bench.tap("ctrl-d");
    bench.pass(16);
    bench.tap("r");
    assert_eq!(told(&bench), "The pieces are being made ready.");
    // For the crate that was chosen at the press, though the new one is chosen once it is made.
    bench.wait("the turn", |bench| {
        let text = unsaved(bench, &folder).unwrap_or_default();
        turn_in(&text, "yard/crate_2") == Some(15.0)
    });
}

#[gpui_kit::test]
fn undo_says_which_piece_it_gave_up(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    // One step to take back, for the button to be there.
    chooses(&mut bench, "yard_crate.kasset");
    bench.press("enter");
    assert!(unsaved(&bench, &folder).is_some());
    if !bench.sees("parts-panel") {
        bench.press("p");
    }

    chooses(&mut bench, "yard_crate.kasset");
    assert!(of_view(&bench, ModelView::has_new_piece));
    bench.click("part-undo");
    // The piece that followed the pointer is given up, and not the step before it.
    assert!(!of_view(&bench, ModelView::has_new_piece));
    assert!(unsaved(&bench, &folder).is_some());
    assert_eq!(told(&bench), "yard_crate is taken back");
}

#[gpui_kit::test]
fn a_piece_taken_back_by_undo_is_no_longer_in_the_panel(cx: &mut TestAppContext) {
    // A yard that takes a while to make: the model still has the piece while nothing gives it any more.
    let slow = YARD.replace(
        "make = function()\n",
        "make = function()\nfor _ = 1, 1e7 do end\n",
    );
    let files = [
        ("yard.kasset", &*slow),
        ("yard_crate.kasset", CRATE),
        ("yard_shed.kasset", SHED),
    ];
    let (mut bench, _) = placing_in(&files, cx);
    if !bench.sees("parts-panel") {
        bench.press("p");
    }
    chooses(&mut bench, "yard_crate.kasset");
    bench.press("enter");
    // It is chosen once the script made it.
    let is_put = |bench: &Bench| {
        picked(bench)
            .iter()
            .any(|name| name.starts_with("yard_crate"))
    };
    bench.wait("the piece put down", is_put);
    bench.settle();
    assert!(bench.sees("place-away"));

    bench.click("part-undo");
    assert!(picked(&bench).is_empty(), "{:?}", picked(&bench));
    assert!(!bench.sees("place-gone"));
}
