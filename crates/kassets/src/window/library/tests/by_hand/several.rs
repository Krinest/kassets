//! Several pieces that are chosen, which move, turn, go away and are repeated as one.

use super::mended::holds;
use super::more::*;
use super::*;

const CRATES: [&str; 4] = [
    "yard/crate_1",
    "yard/crate_2",
    "yard/crate_3",
    "yard/crate_4",
];

/// The two crates of the middle of the row, the one that is taken first.
pub(super) const PAIR: [&str; 2] = ["yard/crate_2", "yard/crate_3"];

/// Two crates with a plank on both.
const BRIDGE: &str = "\
local crate = require('./yard_crate.kasset')
local plank = require('./yard_plank.kasset')
return ka.model({ version = 1, make = function()
return ka.part('yard', {
ka.part('slab', { ka.box(10, 0.1, 8):move(0, -0.05, 0) }),
crate:make():move(-1, 0, 0):named('left'),
crate:make():move(1, 0, 0):named('right'),
plank:make():move(0, 0.8, 0):named('plank'),
})
end })
";

const PLANK: &str = "\
return ka.model({ version = 1, make = function()
return ka.part('plank', { ka.box(3, 0.1, 0.4):move(0, 0.05, 0) })
end })
";

/// Chooses all of these, the first of which leads.
pub(super) fn picks_all(bench: &mut Bench, keys: &[&str]) {
    let targets = keys.iter().map(|key| Target::Object((*key).to_owned()));
    let targets: Vec<Target> = targets.collect();
    bench.library.update(&mut bench.cx, |library, cx| {
        library.view.update(cx, |view, cx| {
            let places = view.parts.tree().places();
            let rows: Vec<usize> = targets.iter().map(|target| places[target]).collect();
            view.parts.choose_all(&rows);
            cx.notify();
        });
    });
    bench.settle();
}

/// The names of the pieces that are chosen, in order.
pub(super) fn picked(bench: &Bench) -> Vec<String> {
    of_view(bench, |view| {
        let tree = view.parts.tree();
        let keys = view.parts.chosen().iter();
        let keys = keys.map(|row| tree.piece_key(*row).expect("a piece"));
        let mut names: Vec<String> = keys
            .map(|key| key.rsplit('/').next().unwrap().to_owned())
            .collect();
        names.sort();
        names
    })
}

/// Where a text puts the pivot of the piece of this name.
#[track_caller]
pub(super) fn place_of(text: &str, name: &str) -> [f64; 3] {
    let all = places(text);
    let found = all.into_iter().find(|(it, ..)| it == name);
    found.unwrap_or_else(|| panic!("no {name}: {text}")).1
}

#[gpui_kit::test]
fn four_crates_that_are_chosen_are_dragged_together(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    picks_all(
        &mut bench,
        &[
            "yard/crate_2",
            "yard/crate_1",
            "yard/crate_3",
            "yard/crate_4",
        ],
    );
    assert_eq!(bench.label("place-origin"), "crate_2 and 3 others.");
    drags_second(&mut bench, Vec3::new(-1.0, 0.0, 2.2));
    for (name, x) in [
        ("crate_1", -2.5),
        ("crate_2", -1.0),
        ("crate_3", 0.5),
        ("crate_4", 2.0),
    ] {
        assert_there(&bench, name, Vec3::new(x, 0.0, 2.2));
    }
    let text = unsaved(&bench, &folder).expect("they moved");
    assert_eq!(places(&text).len(), 4, "{text}");
    assert_eq!(picked(&bench).len(), 4);
    // All of it is one step.
    bench.press("ctrl-z");
    assert_eq!(unsaved(&bench, &folder), None);
    assert_there(&bench, "crate_4", Vec3::new(2.0, 0.0, 1.0));

    // A press that moves nothing is for the one that is under it.
    let at = in_window(&bench, LID);
    presses_at(&mut bench, at);
    lets_go(&mut bench, at);
    assert_eq!(picked(&bench), ["crate_2"]);
    assert_eq!(unsaved(&bench, &folder), None);
}

#[gpui_kit::test]
fn a_piece_that_is_not_one_of_those_chosen_is_dragged_alone(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    picks_all(&mut bench, &["yard/crate_1", "yard/crate_4"]);
    drags_second(&mut bench, Vec3::new(-1.0, 0.0, 2.2));
    let text = unsaved(&bench, &folder).expect("it moved");
    assert_near(only_place(&text).0, Vec3::new(-1.0, 0.0, 2.2));
    assert_eq!(picked(&bench), ["crate_2"]);
}

#[gpui_kit::test]
fn what_stands_on_two_of_them_goes_once(cx: &mut TestAppContext) {
    let files = [
        ("yard.kasset", BRIDGE),
        ("yard_crate.kasset", CRATE),
        ("yard_plank.kasset", PLANK),
    ];
    let (mut bench, folder) = placing_in(&files, cx);
    picks_all(&mut bench, &["yard/left", "yard/right"]);
    bench.press("pageup");
    let text = unsaved(&bench, &folder).expect("they moved");
    assert_eq!(places(&text).len(), 3, "{text}");
    assert_eq!(place_of(&text, "left"), [-1.0, 0.1, 0.0]);
    assert_eq!(place_of(&text, "right"), [1.0, 0.1, 0.0]);
    assert_eq!(place_of(&text, "plank"), [0.0, 0.9, 0.0]);
    bench.press("ctrl-z");

    // With Ctrl, the two go without it.
    bench.press("ctrl-right");
    let text = unsaved(&bench, &folder).expect("they moved");
    let names: Vec<String> = places(&text).into_iter().map(|(name, ..)| name).collect();
    assert_eq!(names, ["left", "right"], "{text}");
    bench.press("ctrl-z");

    bench.press("delete");
    assert_eq!(
        told(&bench),
        "plank stood on them, and now hangs over nothing"
    );
}

#[gpui_kit::test]
fn they_keep_their_heights_over_a_slab(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    picks_all(&mut bench, &["yard/crate_2", "yard/crate_4"]);
    // The one that leads goes on the lid of the third one, and the other one on nothing.
    drags_second(&mut bench, Vec3::new(0.5, 0.8, 1.0));
    let text = unsaved(&bench, &folder).expect("they moved");
    assert_near(place_of(&text, "crate_2"), Vec3::new(0.5, 0.8, 1.0));
    assert_near(place_of(&text, "crate_4"), Vec3::new(3.5, 0.8, 1.0));
    assert_eq!(places(&text).len(), 2, "{text}");
}

#[gpui_kit::test]
fn they_turn_around_their_middle(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    let assert_turned = |bench: &Bench| {
        let text = unsaved(bench, &folder).expect("they turned");
        assert_eq!(place_of(&text, "crate_2"), [-0.25, 0.0, 1.75], "{text}");
        assert_eq!(place_of(&text, "crate_3"), [-0.25, 0.0, 0.25], "{text}");
        assert!(places(&text).iter().all(|(.., turn)| *turn == 90.0));
    };
    picks_all(&mut bench, &PAIR);
    // By the key, which is held: it is one step.
    bench.press("r");
    holds(&mut bench, "r", 5);
    assert_turned(&bench);
    bench.press("ctrl-z");
    assert_eq!(unsaved(&bench, &folder), None);

    // By the ring, which is around their middle.
    let handle = of_view(&bench, ModelView::ring_handle).expect("a ring");
    let beside = in_window(&bench, Vec3::new(-0.25 + 1.2, 0.0, 1.0));
    drags(&mut bench, handle, beside);
    assert_turned(&bench);
    assert_eq!(picked(&bench).len(), 2);
}

#[gpui_kit::test]
fn they_line_up_by_the_box_around_them_all(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    picks_all(&mut bench, &PAIR);
    // The far side of the other one comes three pixels past the near side of the last crate, in front of it.
    let from = in_window(&bench, LID);
    let there = LID + Vec3::new(0.7, 0.0, 1.4);
    let beside = in_window(&bench, there) + point(px(3.0), px(0.0));
    leads(&mut bench, from, beside, Modifiers::none());
    let lined = of_view(&bench, ModelView::lined_up);
    assert!(
        lined.len() == 1 && lined[0].starts_with("crate_4, "),
        "{lined:?}"
    );
    lets_go(&mut bench, beside);
    let text = unsaved(&bench, &folder).expect("they moved");
    assert_eq!(place_of(&text, "crate_2")[0], -0.3, "{text}");
    assert_eq!(place_of(&text, "crate_3")[0], 1.2, "{text}");
}

#[gpui_kit::test]
fn they_are_taken_away_and_repeated_in_one_step(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    picks_all(&mut bench, &PAIR);
    bench.press("delete");
    let text = unsaved(&bench, &folder).expect("they are gone");
    assert_eq!(text.matches("gone = true").count(), 2, "{text}");
    assert_eq!(
        bench.label("place-gone"),
        "Taken away by hand. The script still gives them."
    );
    bench.press("ctrl-z");
    assert_eq!(unsaved(&bench, &folder), None);

    // The box around both is 2.3 m long, and the next group goes on from the last.
    for count in [2, 4] {
        bench.press("ctrl-d");
        bench.wait("the run", |bench| crates_put_down(bench).len() == count);
        bench.rests();
        let chosen = picked(&bench);
        assert_eq!(chosen.len(), 2);
        assert!(chosen.iter().all(|name| name.starts_with("yard_crate_")));
    }
    let text = unsaved(&bench, &folder).expect("four more");
    let mut along: Vec<f64> = places(&text).iter().map(|(_, at, _)| at[0]).collect();
    along.sort_by(f64::total_cmp);
    assert_eq!(along, [1.3, 2.8, 3.6, 5.1], "{text}");
    bench.press("ctrl-z");
    let text = unsaved(&bench, &folder).expect("two more");
    assert_eq!(places(&text).len(), 2, "{text}");
    bench.press("ctrl-z");
    assert_eq!(unsaved(&bench, &folder), None);
}

#[gpui_kit::test]
fn one_that_cannot_move_is_said_and_the_others_go(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    let [first, second] = PAIR;
    picks_all(&mut bench, &[first, second, "yard/slab", "yard/shed/door"]);
    bench.press("pageup");
    let slab = "slab is drawn by yard.kasset, not placed: its lines say where";
    assert_eq!(told(&bench), format!("{slab}. Another one stays too"));
    let text = unsaved(&bench, &folder).expect("they moved");
    assert_eq!(places(&text).len(), 2, "{text}");
    assert_eq!(place_of(&text, "crate_2"), [-1.0, 0.1, 1.0]);
    assert_eq!(place_of(&text, "crate_3"), [0.5, 0.1, 1.0]);
    bench.press("ctrl-z");

    // A part of one that moves goes with it, and nothing is said of it.
    picks_all(&mut bench, &[first, "yard/shed", "yard/shed/door"]);
    bench.press("pageup");
    assert_eq!(told(&bench), "");
    let text = unsaved(&bench, &folder).expect("they moved");
    assert_eq!(places(&text).len(), 2, "{text}");
}

#[gpui_kit::test]
fn an_arrow_moves_them_all_and_is_one_step(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    picks_all(&mut bench, &CRATES);
    let before = of_view(&bench, ModelView::loads);
    bench.press("right");
    holds(&mut bench, "right", 3);
    assert_eq!(of_view(&bench, ModelView::loads), before + 1);
    let text = unsaved(&bench, &folder).expect("they moved");
    let [x, _, z] = place_of(&text, "crate_1");
    let way = [x + 2.5, z - 1.0];
    assert!((way[0].hypot(way[1]) - 0.4).abs() < 1e-9, "{text}");
    for (key, before) in CRATES.iter().zip([-2.5, -1.0, 0.5, 2.0]) {
        let name = key.trim_start_matches("yard/");
        let [x, _, z] = place_of(&text, name);
        let aside = (x - before - way[0]).hypot(z - 1.0 - way[1]);
        assert!(aside < 1e-9, "{name} goes another way: {text}");
    }
    bench.press("ctrl-z");
    assert_eq!(unsaved(&bench, &folder), None);
}

#[gpui_kit::test]
fn a_number_moves_them_all_by_as_much(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    picks_all(&mut bench, &PAIR);
    for to in [-0.9, -0.8] {
        bench.library.update(&mut bench.cx, |library, cx| {
            let view = &library.view;
            view.update(cx, |view, cx| view.steps_x(PAIR[0], to, cx));
        });
        bench.settle();
    }
    let text = unsaved(&bench, &folder).expect("they moved");
    assert_eq!(place_of(&text, "crate_2"), [-0.8, 0.0, 1.0]);
    assert_eq!(place_of(&text, "crate_3"), [0.7, 0.0, 1.0]);
    bench.press("ctrl-z");
    assert_eq!(unsaved(&bench, &folder), None);
}

#[gpui_kit::test]
fn one_piece_moves_as_before(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    picks_all(&mut bench, &PAIR[..1]);
    // Around its own pivot: only its turn is written.
    bench.press("r");
    let text = unsaved(&bench, &folder).expect("it turned");
    assert_eq!(only_place(&text).1, 15.0);
    assert!(!text.contains("at = "), "{text}");
    bench.press("ctrl-z");
    drags_second(&mut bench, Vec3::new(-1.0, 0.0, 2.2));
    let text = unsaved(&bench, &folder).expect("it moved");
    assert_near(only_place(&text).0, Vec3::new(-1.0, 0.0, 2.2));
    assert_eq!(picked(&bench), ["crate_2"]);
}

#[gpui_kit::test]
fn a_click_with_ctrl_chooses_the_whole_piece_too(cx: &mut TestAppContext) {
    let (mut bench, _) = placing(cx);
    picks_all(&mut bench, &PAIR[..1]);
    let door = in_window(&bench, pivot(&bench, "shed") + Vec3::new(0.0, 0.9, 0.745));
    for expected in [&["crate_2", "shed"][..], &["crate_2"][..]] {
        let held = Modifiers::control();
        bench.cx.simulate_mouse_move(door, None, held);
        bench.cx.simulate_mouse_down(door, MouseButton::Left, held);
        bench.cx.simulate_mouse_up(door, MouseButton::Left, held);
        bench.settle();
        assert_eq!(picked(&bench), expected);
    }
}
