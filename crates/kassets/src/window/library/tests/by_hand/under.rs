//! A piece that is held stays under the pointer when the camera moves and the pointer does not.

use gpui_kit::{ScrollDelta, ScrollEvent};

use super::more::*;
use super::*;

/// How far the pointer is, in pixels, from a point over the pivot of a piece.
fn aside(bench: &Bench, name: &str, up: f32, at: Point<Pixels>) -> f32 {
    let away = in_window(bench, pivot(bench, name) + Vec3::Y * up) - at;
    f32::from(away.x).hypot(f32::from(away.y))
}

/// One more crate that follows the pointer, lined up with nothing, and where the pointer is.
fn leads_new(bench: &mut Bench, there: Vec3) -> (String, Point<Pixels>) {
    chooses(bench, "yard_crate.kasset");
    let name = crates_put_down(bench).remove(0);
    let at = in_window(bench, there);
    bench.cx.simulate_mouse_move(at, None, Modifiers::alt());
    bench.cx.run_until_parked();
    assert_there(bench, &name, there);
    (name, at)
}

#[gpui_kit::test]
fn a_new_piece_follows_the_keys_of_the_camera(cx: &mut TestAppContext) {
    let (mut bench, _) = placing(cx);
    let (name, at) = leads_new(&mut bench, Vec3::new(-3.0, 0.0, 2.4));
    for key in ["shift-right", "6"] {
        let before = pivot(&bench, &name);
        bench.press(key);
        let away = aside(&bench, &name, 0.0, at);
        assert!(away < 2.0, "{key}: {away} pixels aside");
        assert!(pivot(&bench, &name).distance(before) > 0.1, "{key}");
    }
}

#[gpui_kit::test]
fn a_new_piece_follows_as_the_panel_goes_and_comes(cx: &mut TestAppContext) {
    let (mut bench, _) = placing(cx);
    let (name, at) = leads_new(&mut bench, Vec3::new(-1.0, 0.0, 2.0));
    for _ in 0..2 {
        let (was_there, before) = (bench.sees("parts-panel"), pivot(&bench, &name));
        bench.press("p");
        assert_ne!(bench.sees("parts-panel"), was_there);
        let away = aside(&bench, &name, 0.0, at);
        assert!(
            away < 2.0,
            "{away} pixels aside, as the panel was {was_there}"
        );
        assert!(pivot(&bench, &name).distance(before) > 0.1);
    }
}

#[gpui_kit::test]
fn a_new_piece_comes_once_the_camera_is_let_go(cx: &mut TestAppContext) {
    let (mut bench, _) = placing(cx);
    // Farther than what the camera looks at: it does not go as far as the pointer in the picture.
    let (name, at) = leads_new(&mut bench, Vec3::new(-4.2, 0.0, -2.2));
    let before = pivot(&bench, &name);
    let to = at + point(px(120.0), px(-60.0));
    let (cx, held) = (&mut bench.cx, Modifiers::alt());
    cx.simulate_mouse_down(at, MouseButton::Right, held);
    cx.simulate_mouse_move(to, MouseButton::Right, held);
    cx.run_until_parked();
    assert_eq!(pivot(&bench, &name), before);
    bench.cx.simulate_mouse_up(to, MouseButton::Right, held);
    bench.settle();
    let away = aside(&bench, &name, 0.0, to);
    assert!(away < 2.0, "{away} pixels aside");
}

#[gpui_kit::test]
fn a_dragged_piece_follows_a_view(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    let from = in_window(&bench, LID);
    let to = in_window(&bench, LID + Vec3::Z * 1.2);
    leads(&mut bench, from, to, Modifiers::alt());
    let before = pivot(&bench, "crate_2");
    bench.press("6");
    let there = pivot(&bench, "crate_2");
    assert!(there.distance(before) > 0.1, "{there}");
    // It was taken by the middle of its lid.
    let away = aside(&bench, "crate_2", 0.8, to);
    assert!(away < 2.0, "{away} pixels aside");
    lets_go(&mut bench, to);
    let text = unsaved(&bench, &folder).expect("it moved");
    assert_near(only_place(&text).0, there);
}

#[gpui_kit::test]
fn the_ring_follows_a_view(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    let lid = in_window(&bench, LID);
    presses_at(&mut bench, lid);
    lets_go(&mut bench, lid);
    let handle = of_view(&bench, ModelView::ring_handle).expect("a ring");
    let beside = in_window(&bench, SECOND + Vec3::X * 1.2);
    leads(&mut bench, handle, beside, Modifiers::none());
    bench.press("6");
    let (eye, way) = of_view(&bench, |view| view.line_at(beside)).expect("a line");
    let away = eye + way * (-eye.y / way.y) - SECOND;
    let turn = f64::from(away.x.atan2(away.z)).to_degrees();
    lets_go(&mut bench, beside);
    let text = unsaved(&bench, &folder).expect("it is turned");
    let found = only_place(&text).1;
    // It goes by five degrees, and was at 90 before the view.
    assert!(
        (found - turn).abs() < 3.0 && found != 90.0,
        "{found}, and not {turn}"
    );
}

#[gpui_kit::test]
fn a_press_after_the_wheel_leaves_the_picture_where_it_is(cx: &mut TestAppContext) {
    let (mut bench, _) = placing(cx);
    let at = in_window(&bench, Vec3::new(-3.0, 0.0, 2.4));
    bench.cx.simulate_mouse_move(at, None, Modifiers::none());
    bench.cx.simulate_event(ScrollEvent {
        position: at,
        delta: ScrollDelta::Lines(point(0.0, 3.0)),
        ..ScrollEvent::default()
    });
    bench.settle();
    let lid = in_window(&bench, LID);
    presses_at(&mut bench, lid);
    bench.settle();
    let away = in_window(&bench, LID) - lid;
    let away = f32::from(away.x).hypot(f32::from(away.y));
    lets_go(&mut bench, lid);
    assert!(away < 0.1, "the picture slid by {away} pixels");
}
