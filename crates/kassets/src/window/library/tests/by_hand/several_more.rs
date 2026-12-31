//! What a review of the pieces that are chosen together found: turns one after the other, a run under a drag, a
//! mirror, one that is taken away among them, and what is taken back.

use super::more::*;
use super::several::{PAIR, picked, picks_all, place_of};
use super::*;

/// Three crates, none at one corner, whose pivots have the origin in their middle. Turned by 150 degrees, they are
/// at the millimetre to less than a tenth.
const CORNERS: &str = "\
local crate = require('./yard_crate.kasset')
return ka.model({ version = 1, make = function()
return ka.part('yard', {
ka.part('slab', { ka.box(10, 0.1, 8):move(0, -0.05, 0) }),
crate:make():move(-0.448, 0, -0.448):named('one'),
crate:make():move(0.896, 0, -0.448):named('two'),
crate:make():move(-0.448, 0, 0.896):named('three'),
})
end })
";

/// A crate in a group that is turned, one in a mirror, and one in neither.
const GROUPS: &str = "\
local crate = require('./yard_crate.kasset')
return ka.model({ version = 1, make = function()
return ka.part('yard', {
ka.part('slab', { ka.box(10, 0.1, 10):move(0, -0.05, 0) }),
ka.part('turned', { crate:make():named('one') }):turn('y', 90),
ka.part('mirrored', { crate:make():move(2, 0, 0):named('two') }):mirror('x'),
crate:make():move(1, 0, 3):named('three'),
})
end })
";

const NAMES: [&str; 3] = ["one", "two", "three"];

/// The first of these scripts, beside the crate, in the mode.
fn placing_crates(yard: &str, cx: &mut TestAppContext) -> (Bench, PathBuf) {
    placing_in(&[("yard.kasset", yard), ("yard_crate.kasset", CRATE)], cx)
}

/// How far each of three things is from the next.
fn apart(places: [Vec3; 3]) -> [f32; 3] {
    [0, 1, 2].map(|at| places[at].distance(places[(at + 1) % 3]))
}

/// The same, in a text.
fn apart_in(text: &str) -> [f64; 3] {
    let places = NAMES.map(|name| place_of(text, name));
    [0, 1, 2].map(|at| {
        let [one, other] = [places[at], places[(at + 1) % 3]];
        (one[0] - other[0]).hypot(one[2] - other[2])
    })
}

#[gpui_kit::test]
fn turning_and_turning_back_gives_the_place_of_before(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing_crates(CORNERS, cx);
    picks_all(&mut bench, &["yard/one", "yard/two", "yard/three"]);
    bench.press("r");
    let once = unsaved(&bench, &folder);
    assert!(once.is_some());
    bench.press("alt-r");
    assert_eq!(unsaved(&bench, &folder), None);
    // Each press is a step.
    bench.press("ctrl-z");
    assert_eq!(unsaved(&bench, &folder), once);
    bench.press("ctrl-z");
    assert_eq!(unsaved(&bench, &folder), None);

    // Ten presses are as far as one drag of the ring.
    for _ in 0..10 {
        bench.press("r");
    }
    let pressed = unsaved(&bench, &folder).expect("they turned");
    let (width, depth) = (1.344_f64, 1.344_f64);
    let before = [width, width.hypot(depth), depth];
    for (now, before) in apart_in(&pressed).into_iter().zip(before) {
        assert!((now - before).abs() < 1e-4, "{now}, and not {before}");
    }
    for _ in 0..10 {
        bench.press("ctrl-z");
    }
    assert_eq!(unsaved(&bench, &folder), None);
    let handle = of_view(&bench, ModelView::ring_handle).expect("a ring");
    let angle = 150.0_f32.to_radians();
    let there = Vec3::new(angle.sin(), 0.0, angle.cos()) * 1.5;
    let there = in_window(&bench, there);
    drags(&mut bench, handle, there);
    assert_eq!(unsaved(&bench, &folder), Some(pressed));
    bench.press("ctrl-z");

    // What is done between two turns is kept.
    for key in ["r", "right", "alt-r"] {
        bench.press(key);
    }
    let text = unsaved(&bench, &folder).expect("they were pushed");
    assert!(places(&text).iter().all(|(.., turn)| *turn == 0.0));
}

/// Three crates are dragged, the second one first, and the script then only has these. The text once the hand
/// let go.
fn drags_under_a_run(rows: &str, cx: &mut TestAppContext) -> (Bench, Option<String>) {
    let (mut bench, folder) = placing(cx);
    picks_all(
        &mut bench,
        &["yard/crate_2", "yard/crate_3", "yard/crate_4"],
    );
    let [from, to] = [LID, LID + Vec3::new(0.0, 0.0, 1.2)].map(|at| in_window(&bench, at));
    leads(&mut bench, from, to, Modifiers::none());
    let before = reading(&bench);
    let yard = YARD.replacen("for i = 1, 4", rows, 1);
    bench.save(&folder.join("yard.kasset"), &yard);
    bench.wait("the run", |bench| reading(bench) != before);
    bench.rests();
    lets_go(&mut bench, to);
    let text = unsaved(&bench, &folder);
    (bench, text)
}

#[gpui_kit::test]
fn only_what_a_run_under_a_drag_left_is_written(cx: &mut TestAppContext) {
    let (_, text) = drags_under_a_run("for i = 1, 3", cx);
    let text = text.expect("two moved");
    let names: Vec<String> = places(&text).into_iter().map(|(name, ..)| name).collect();
    assert_eq!(names, ["crate_2", "crate_3"], "{text}");
}

#[gpui_kit::test]
fn a_run_that_takes_the_one_that_leads_moves_none(cx: &mut TestAppContext) {
    let (bench, text) = drags_under_a_run("for i = 3, 4", cx);
    assert_eq!(text, None);
    let why = "crate_2 is not placed by yard.kasset any more: none of the 3 was moved";
    assert_eq!(told(&bench), why);
}

#[gpui_kit::test]
fn several_of_other_groups_go_the_same_way_whoever_leads(cx: &mut TestAppContext) {
    let (mut bench, _) = placing_crates(GROUPS, cx);
    let there = |bench: &Bench| NAMES.map(|name| pivot(bench, name));
    let before = there(&bench);
    let mut keys = ["yard/turned/one", "yard/mirrored/two", "yard/three"];
    let mut turned = None;
    for _ in 0..3 {
        picks_all(&mut bench, &keys);
        bench.press("right");
        let pushed = there(&bench);
        let way = pushed[0] - before[0];
        assert!((way.length() - 0.1).abs() < 2e-3, "{way}");
        for (now, before) in pushed.into_iter().zip(before) {
            assert!((now - before).distance(way) < 2e-3, "{keys:?}: {pushed:?}");
        }
        bench.press("ctrl-z");

        bench.press("r");
        let now = there(&bench);
        assert!(now[0].distance(before[0]) > 0.1, "{now:?}");
        for (now, before) in apart(now).into_iter().zip(apart(before)) {
            assert!((now - before).abs() < 2e-3, "{now}, and not {before}");
        }
        for (one, other) in now.into_iter().zip(turned.unwrap_or(now)) {
            assert!(
                one.distance(other) < 2e-3,
                "{keys:?}: {one}, and not {other}"
            );
        }
        turned = Some(now);
        bench.press("ctrl-z");
        keys.rotate_left(1);
    }
}

#[gpui_kit::test]
fn ctrl_on_the_ring_takes_nobody_out_of_the_choice(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    for keys in [&PAIR[..], &PAIR[..1]] {
        picks_all(&mut bench, keys);
        let handle = of_view(&bench, ModelView::ring_handle).expect("a ring");
        let held = Modifiers::control();
        bench.cx.simulate_mouse_move(handle, None, held);
        (bench.cx).simulate_mouse_down(handle, MouseButton::Left, held);
        (bench.cx).simulate_mouse_up(handle, MouseButton::Left, held);
        bench.settle();
        assert_eq!(picked(&bench).len(), keys.len());
        assert_eq!(unsaved(&bench, &folder), None);
    }
}

#[gpui_kit::test]
fn several_are_done_again_and_given_up(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    picks_all(&mut bench, &PAIR);
    drags_second(&mut bench, Vec3::new(-1.0, 0.0, 2.2));
    let moved = unsaved(&bench, &folder);
    assert_eq!(moved.as_deref().map(|text| places(text).len()), Some(2));
    let there = |bench: &Bench| ["crate_2", "crate_3"].map(|name| pivot(bench, name));
    let after = there(&bench);
    bench.press("ctrl-z");
    assert_eq!(unsaved(&bench, &folder), None);
    bench.press("ctrl-shift-z");
    assert_eq!(unsaved(&bench, &folder), moved);
    assert_eq!(there(&bench), after);

    // Escape gives back all that is held.
    picks_all(&mut bench, &PAIR);
    let from = in_window(&bench, after[0] + Vec3::Y * 0.8);
    presses_at(&mut bench, from);
    goes_to(&mut bench, from + point(px(40.0), px(30.0)));
    assert!(there(&bench)[1].distance(after[1]) > 0.05);
    bench.press("escape");
    lets_go(&mut bench, from);
    assert_eq!(unsaved(&bench, &folder), moved);
    assert_eq!(there(&bench), after);
}

#[gpui_kit::test]
fn one_taken_away_among_those_chosen_comes_back_as_the_script_says(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    picks_all(&mut bench, &PAIR[..1]);
    bench.press("delete");
    picks_all(
        &mut bench,
        &["yard/crate_3", "yard/crate_4", "yard/crate_2"],
    );
    assert_eq!(bench.label("place-origin"), "crate_3 and 1 other.");
    bench.press("pageup");
    let text = unsaved(&bench, &folder).expect("two moved");
    assert_eq!(text.matches("gone = true").count(), 1, "{text}");
    assert_eq!(text.matches("at = ").count(), 2, "{text}");
    assert_there(&bench, "crate_4", Vec3::new(2.0, 0.1, 1.0));
    // For them all, in one step.
    bench.click("place-as-script");
    assert_eq!(unsaved(&bench, &folder), None);
    assert_there(&bench, "crate_4", Vec3::new(2.0, 0.0, 1.0));
    bench.press("ctrl-z");
    assert_eq!(unsaved(&bench, &folder), Some(text));
}

#[gpui_kit::test]
fn a_pile_that_is_chosen_whole_keeps_its_heights(cx: &mut TestAppContext) {
    let (mut bench, folder) = piles(cx);
    picks_all(&mut bench, &["yard/high", "yard/middle", "yard/low"]);
    // By the one that is on the others.
    let lid = Vec3::Y * 2.4;
    let by = Vec3::new(0.0, 0.0, 1.7);
    let [from, to] = [lid, lid + by].map(|at| in_window(&bench, at));
    drags(&mut bench, from, to);
    for (name, height) in [("low", 0.0), ("middle", 0.8), ("high", 1.6)] {
        assert_there(&bench, name, by.with_y(height));
    }
    let text = unsaved(&bench, &folder).expect("they moved");
    assert_eq!(places(&text).len(), 3, "{text}");
}

#[gpui_kit::test]
fn one_that_cannot_be_repeated_leaves_them_all(cx: &mut TestAppContext) {
    // The model of the lamp has no file of its own.
    let lamp = "\
local lamp = ka.model({ version = 1, make = function()
return ka.part('lamp', { ka.box(0.2, 1, 0.2):move(0, 0.5, 0) })
end })
return ka.model({
version = 1,
placed = './yard.placed.toml',
";
    let yard = YARD
        .replacen("return ka.model({\nversion = 1,\n", lamp, 1)
        .replacen(
            "shed:make()",
            "lamp:make():move(-3, 0, -1.5):named('lamp'),\nshed:make()",
            1,
        );
    let files = [
        ("yard.kasset", &*yard),
        ("yard_crate.kasset", CRATE),
        ("yard_shed.kasset", SHED),
        ("yard.placed.toml", "version = 1\n"),
    ];
    let (mut bench, folder) = placing_in(&files, cx);
    picks_all(&mut bench, &[PAIR[0], "yard/lamp"]);
    bench.press("ctrl-d");
    let why = "the model of lamp stays in the script that places it: only one that has a file of its own is \
               put down. Nothing is repeated";
    assert_eq!(told(&bench), why);
    assert_eq!(unsaved(&bench, &folder), None);
}
