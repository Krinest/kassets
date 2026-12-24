//! The model beside the panel of its parts.

use gpui_design_system::motion::PANEL;

use super::parts::*;
use super::*;

/// The height of the pictures here.
const HIGH: f32 = 400.0;
/// On the side of the box on the left, in a picture of 1200 x 400 whose panel cuts the other one.
const ON_LEFT: (f32, f32) = (349.0, 200.0);

type Opening = (Screen, Entity<ModelView>, VisualTestContext);

/// The boxes in a picture of that width: about 795 of its pixels, in its middle, are theirs.
fn open_in(width: f32, cx: &mut TestAppContext) -> Opening {
    resized(open_boxes(cx), width)
}

/// The same in another window.
fn open_another_in(width: f32, cx: &mut TestAppContext) -> Opening {
    resized(open_these(boxes(), cx), width)
}

fn resized((screen, view, mut cx): Opening, width: f32) -> Opening {
    cx.simulate_resize(around(width, HIGH));
    settle(&mut cx);
    (screen, view, cx)
}

/// The camera of the picture, and how far to the right it is in pixels.
fn seen(view: &Entity<ModelView>, cx: &VisualTestContext) -> (Camera, f32) {
    view.read_with(cx, |view, cx| {
        let now = cx.background_executor().now();
        let (camera, across) = view.pose.seen(now);
        (camera, across * HIGH)
    })
}

fn close_the_panel(cx: &mut VisualTestContext) {
    click("parts-close", cx);
    assert!(!has("parts-panel", cx));
}

#[gpui_kit::test]
fn a_model_that_the_panel_would_cut_glides_beside_it(cx: &mut TestAppContext) {
    let (_, view, mut window) = open_in(1200.0, cx);
    let camera = state(&view, &window).0;
    assert_eq!(seen(&view, &window), (camera, 0.0));
    // It takes its time, then the window has nothing to do.
    window.update(|_, cx| cx.set_reduce_motion(false));
    window.simulate_keystrokes("p");
    pass(PANEL / 4, &mut window);
    pass(PANEL / 4, &mut window);
    let (_, half) = seen(&view, &window);
    settle(&mut window);
    let (there, across) = seen(&view, &window);
    assert!(across < half && half < 0.0, "{half} then {across}");
    assert!(!pass(Duration::from_secs(60), &mut window));
    // At the same distance: it fits. Its end was near 997 and the panel is at 900.
    assert_eq!(there, camera);
    assert!((-125.0..-97.0).contains(&across), "{across}");
    // The picture is where it is said to be.
    click_at((851.0 + across, 200.0), Modifiers::none(), &mut window);
    assert_eq!(chosen(&view, &window), [RIGHT]);
    assert_eq!(seen(&view, &window), (camera, across));

    // Where it does not fit, it is seen from the same side, a little further. It is there at once
    // without motion.
    let (_, view, mut window) = open_another_in(1000.0, cx);
    let camera = state(&view, &window).0;
    window.simulate_keystrokes("p");
    window.run_until_parked();
    let (there, across) = seen(&view, &window);
    assert_eq!((there.yaw, there.pitch), (camera.yaw, camera.pitch));
    assert_eq!(there.target, camera.target);
    let further = there.distance / camera.distance;
    assert!((1.05..1.5).contains(&further), "{further}");
    assert!((across + 150.0).abs() < 2.0, "{across}");
    assert_eq!(state(&view, &window).0, camera);
}

#[gpui_kit::test]
fn after_the_glide_a_second_click_still_takes_what_contains_it(cx: &mut TestAppContext) {
    let (_, view, mut window) = open_in(1200.0, cx);
    let none = Modifiers::none();
    click_at(ON_LEFT, none, &mut window);
    assert_eq!(chosen(&view, &window), [LEFT_WOOD]);
    let (_, across) = seen(&view, &window);
    assert!(across < -100.0, "{across}");
    click_at((ON_LEFT.0 + across, ON_LEFT.1), none, &mut window);
    assert_eq!(chosen(&view, &window), [LEFT]);

    // Two fast ones are at the same place of the window, which the box has left meanwhile.
    close_the_panel(&mut window);
    assert_eq!(seen(&view, &window).1, 0.0);
    let place = (480.0, 200.0);
    click_at(place, none, &mut window);
    assert_eq!(chosen(&view, &window), [LEFT_WOOD]);
    double_click(at(place.0, place.1), &mut window);
    settle(&mut window);
    assert_eq!(chosen(&view, &window), [LEFT]);
}

#[gpui_kit::test]
fn the_model_comes_back_when_the_panel_goes_away(cx: &mut TestAppContext) {
    let (screen, view, mut cx) = open_in(1000.0, cx);
    // What the next start of the window is given.
    let kept =
        |cx: &VisualTestContext| view.read_with(cx, |view, _| view.pose.look(&"boxes.glb".into()));
    let before = (seen(&view, &cx), kept(&cx), screen.picture());
    for _ in 0..3 {
        click_at((290.0, 200.0), Modifiers::none(), &mut cx);
        assert_ne!(seen(&view, &cx), before.0);
        assert_eq!(kept(&cx), before.1);
        close_the_panel(&mut cx);
        assert_eq!(seen(&view, &cx), before.0);
    }
    assert_eq!(kept(&cx), before.1);
    assert_eq!(difference(&before.2, &screen.picture()), 0.0);
}

#[gpui_kit::test]
fn a_camera_moved_since_stays_where_it_is(cx: &mut TestAppContext) {
    let (_, view, mut cx) = open_in(1000.0, cx);
    let first = state(&view, &cx).0;
    click_at((290.0, 200.0), Modifiers::none(), &mut cx);
    let there = seen(&view, &cx);
    press("left", &mut cx);
    let turned = seen(&view, &cx);
    assert_eq!(turned.0.yaw, first.yaw - 12.0);
    assert!((turned.0.distance / there.0.distance - 1.0).abs() < 1e-5);
    assert_eq!(turned.1, there.1);
    close_the_panel(&mut cx);
    assert_eq!(seen(&view, &cx), turned);
    // It is the one of the user from now on, and goes to the middle when they ask for it.
    assert_eq!(state(&view, &cx).0, turned.0);
    press("0", &mut cx);
    assert_eq!(seen(&view, &cx).1, 0.0);
}

#[gpui_kit::test]
fn centre_uses_the_place_that_is_left(cx: &mut TestAppContext) {
    let (_, view, mut cx) = open_in(1500.0, cx);
    let bounds = view.read_with(&cx, |view, _| *view.pose.bounds());
    press("p", &mut cx);
    // It was not cut, and goes to the middle of what is left all the same.
    assert_eq!(seen(&view, &cx).1, 0.0);
    press("0", &mut cx);
    let (_, across) = seen(&view, &cx);
    assert!((across + 150.0).abs() < 1e-2, "{across}");

    cx.simulate_resize(around(800.0, HIGH));
    settle(&mut cx);
    for (key, side) in [("2", View::Front), ("1", View::ThreeQuarters)] {
        press(key, &mut cx);
        // As a picture of the size of what is left.
        let expected = Camera::named(side, &bounds, 500.0 / HIGH);
        let (camera, across) = seen(&view, &cx);
        let share = camera.distance / expected.distance;
        assert!((share - 1.0).abs() < 1e-4, "{key}: {share}");
        assert_eq!((camera.yaw, camera.target), (expected.yaw, expected.target));
        assert!((across + 150.0).abs() < 1e-2, "{key}: {across}");
    }
    close_the_panel(&mut cx);
    let whole = Camera::named(View::ThreeQuarters, &bounds, 800.0 / HIGH);
    assert_eq!(seen(&view, &cx), (whole, 0.0));
}

#[gpui_kit::test]
fn the_chosen_row_stays_in_sight_when_the_list_gets_lower(cx: &mut TestAppContext) {
    let (_, _, mut cx) = open_in(1500.0, cx);
    let is_in_sight = |cx: &mut VisualTestContext| {
        cx.update(|window, _| {
            let list = window.try_find("parts-area").expect("a list").bounds();
            let row = window.try_find(("part", RIGHT));
            row.map(|row| row.bounds()).is_some_and(|row| {
                row.top() >= list.top() - px(1.0) && row.bottom() <= list.bottom() + px(1.0)
            })
        })
    };
    // The whole list is there, and the last row is chosen.
    cx.simulate_resize(around(1500.0, 560.0));
    press("p", &mut cx);
    cx.update(|window, cx| window.click(("part", RIGHT), cx));
    settle(&mut cx);
    assert!(is_in_sight(&mut cx));
    // The colour takes its place from the list.
    click("part-tint", &mut cx);
    assert!(is_in_sight(&mut cx), "the colour is unfolded");
    click("part-tint", &mut cx);
    cx.simulate_resize(around(1500.0, HIGH));
    settle(&mut cx);
    assert!(is_in_sight(&mut cx), "the window is lower");
}
