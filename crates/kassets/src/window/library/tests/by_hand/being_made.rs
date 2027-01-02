//! What is asked of one more piece while it is being made: it is done once the piece is there, in its order.

use super::more::*;
use super::*;

/// The lid of the third crate, which nothing hides.
const ON_IT: Vec3 = Vec3::new(0.5, 0.8, 1.0);

/// Chooses a model in the list of the bar, and does not wait for it: nothing is read until the bench waits.
fn asks_for(bench: &mut Bench, file: &str) {
    bench.click("put-down-open");
    bench.click(&format!("put-down-{file}"));
    let said = told(bench);
    assert!(said.contains("is being made"), "{said}");
}

/// Clicks there, without a drag.
fn clicks_at(bench: &mut Bench, at: Point<Pixels>) {
    presses_at(bench, at);
    lets_go(bench, at);
}

/// Lets the piece be made, and what waited for it be done. The text of the places, if something was put down.
fn made(bench: &mut Bench, folder: &Path) -> Option<String> {
    bench.wait("the piece", |bench| {
        of_view(bench, ModelView::has_new_piece) || unsaved(bench, folder).is_some()
    });
    bench.rests();
    unsaved(bench, folder)
}

#[gpui_kit::test]
fn a_click_while_the_piece_is_being_made_puts_it_down_there(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    asks_for(&mut bench, "yard_crate.kasset");
    let at = in_window(&bench, ON_IT);
    clicks_at(&mut bench, at);
    // The pointer is elsewhere once the piece is there: where the click was is what counts.
    let elsewhere = in_window(&bench, Vec3::new(-3.0, 0.0, 2.4));
    bench
        .cx
        .simulate_mouse_move(elsewhere, None, Modifiers::none());
    bench.cx.run_until_parked();

    let text = made(&mut bench, &folder).expect("it is put down");
    assert!(!of_view(&bench, ModelView::has_new_piece));
    let all = places(&text);
    assert_eq!(all.len(), 1, "{text}");
    assert_near(all[0].1, ON_IT);
    // Once: nothing more is put down, and the click is one step.
    bench.rests();
    assert_eq!(crates_put_down(&bench).len(), 1);
    bench.press("ctrl-z");
    assert_eq!(unsaved(&bench, &folder), None);
}

#[gpui_kit::test]
fn keys_while_the_piece_is_being_made_turn_and_move_it(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    asks_for(&mut bench, "yard_crate.kasset");
    let at = in_window(&bench, ON_IT);
    clicks_at(&mut bench, at);
    for key in ["r", "r", "right"] {
        bench.tap(key);
    }

    let text = made(&mut bench, &folder).expect("it is put down");
    let all = places(&text);
    assert_eq!(all.len(), 1, "{text}");
    let (_, at, turn) = all[0].clone();
    assert_eq!(turn, 30.0, "{text}");
    let at = Vec3::from_array(at.map(|it| it as f32));
    let moved = (at - ON_IT).with_y(0.0).length();
    assert!((moved - 0.1).abs() < 2e-3, "{moved} m: {text}");
    assert!((at.y - ON_IT.y).abs() < 0.01, "{text}");
}

#[gpui_kit::test]
fn a_click_in_the_panel_does_not_give_up_what_is_being_made(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    if !bench.sees("parts-panel") {
        bench.press("p");
    }
    asks_for(&mut bench, "yard_crate.kasset");
    // On rows of the parts, which are chosen, and under them.
    let list = bench.bounds("parts");
    let x = list.left() + px(60.0);
    for down in [14.0, 42.0, 70.0] {
        clicks_at(&mut bench, point(x, list.top() + px(down)));
    }
    clicks_at(&mut bench, point(x, list.bottom() - px(6.0)));
    let said = told(&bench);
    assert!(said.contains("is being made"), "{said}");

    assert_eq!(made(&mut bench, &folder), None);
    assert!(
        of_view(&bench, ModelView::has_new_piece),
        "{}",
        told(&bench)
    );
    let at = in_window(&bench, ON_IT);
    bench.cx.simulate_mouse_move(at, None, Modifiers::none());
    bench.cx.run_until_parked();
    clicks_at(&mut bench, at);
    let text = unsaved(&bench, &folder).expect("it is put down");
    let all = places(&text);
    assert_eq!(all.len(), 1, "{text}");
    assert_near(all[0].1, ON_IT);
}

/// Chooses the model in the list, with the pointer elsewhere on the picture, then clicks on its row, away from the entry,
/// `after` a while or at once, when it is drawn as it closes. Where the piece is put down, and the step is taken back.
fn puts_down_on_the_list(bench: &mut Bench, folder: &Path, after: Option<u64>) -> [f64; 3] {
    let elsewhere = in_window(bench, Vec3::new(-3.0, 0.0, 2.4));
    bench
        .cx
        .simulate_mouse_move(elsewhere, None, Modifiers::none());
    bench.cx.run_until_parked();
    bench.click("put-down-open");
    let entry = bench.bounds("put-down-yard_crate.kasset");
    // Not `Bench::click`, which lets a second go by: the list would be gone.
    let id = SharedString::from("put-down-yard_crate.kasset");
    bench.cx.update(|window, cx| window.click(id, cx));
    match after {
        Some(milliseconds) => bench.pass(milliseconds),
        None => {
            bench.pass(50);
            // It is still there, leaving, over the picture: that is what the click has to go through.
            assert!(bench.sees("put-down-menu"), "the list is gone");
        }
    }
    // Not where the entry was clicked: a second press there is the same gesture going on, not a click.
    let at = point(entry.left() + px(10.0), entry.center().y);
    assert!(
        of_view(bench, |view| view.picture().contains(&at)),
        "{entry:?} is not over the picture"
    );
    clicks_at(bench, at);

    let text = made(bench, folder);
    let text = text.unwrap_or_else(|| panic!("it is put down, {after:?}: {}", told(bench)));
    let all = places(&text);
    assert_eq!(all.len(), 1, "{text}");
    bench.press("ctrl-z");
    assert_eq!(unsaved(bench, folder), None);
    all[0].1
}

#[gpui_kit::test]
fn a_click_at_once_after_the_list_puts_the_piece_down_there(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    // A list that leaves is drawn for a while: the bench has it gone at once.
    bench.calm(false);
    // Once the list is gone, the click is there for sure: that is where the piece goes.
    let later = puts_down_on_the_list(&mut bench, &folder, Some(2000));
    let at_once = puts_down_on_the_list(&mut bench, &folder, None);
    assert_eq!(at_once, later);
}
