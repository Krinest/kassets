//! What goes with a piece that is moved, what it lines up with, and the pieces that a hand adds.

use super::*;

/// Three crates on each other, another one beside them, on a slab.
const PILES: &str = "\
local crate = require('./yard_crate.kasset')
return ka.model({
version = 1,
make = function()
local one = crate:make()
return ka.part('yard', {
ka.part('slab', { ka.box(10, 0.1, 8):move(0, -0.05, 0) }),
one:move(0, 0, 0):named('low'),
one:move(0, 0.8, 0):named('middle'),
one:move(0, 1.6, 0):named('high'),
one:move(3, 0, 0):named('other'),
})
end,
})
";

/// A model that places the yard.
const TOWN: &str = "\
local yard = require('./yard.kasset')
return ka.model({ version = 1, make = function()
return ka.part('town', { yard:make() })
end })
";

/// The middle of the front of the lowest crate, which nothing hides.
const FRONT: Vec3 = Vec3::new(0.0, 0.4, 0.4);

/// The first of these scripts in its tab, in the mode.
pub(super) fn placing_in(files: &[(&str, &str)], cx: &mut TestAppContext) -> (Bench, PathBuf) {
    let (mut bench, folder) = trusted(files, cx);
    let name = files[0].0.trim_end_matches(".kasset");
    bench.wait("the model", |bench| bench.shown().as_deref() == Some(name));
    bench.resize(1500.0, 1200.0);
    bench.press("enter");
    bench.rests();
    enters(&mut bench);
    (bench, folder)
}

#[gpui_kit::test]
fn the_numbers_of_a_piece_have_room(cx: &mut TestAppContext) {
    let (mut bench, _) = placing(cx);
    super::several::picks_all(&mut bench, &["yard/crate_2"]);
    if !bench.sees("place-x-room") {
        bench.press("p");
    }
    // `-12.345` with its unit and its two steps, wherever the panel is as wide as it is at first.
    for id in [
        "place-x",
        "place-y",
        "place-z",
        "place-turn",
        "repeat-more",
        "repeat-gap",
    ] {
        let room = bench.bounds(&format!("{id}-room"));
        assert!(room.size.width >= px(150.0), "{id}: {room:?}");
    }
}

pub(in super::super) fn piles(cx: &mut TestAppContext) -> (Bench, PathBuf) {
    placing_in(&[("yard.kasset", PILES), ("yard_crate.kasset", CRATE)], cx)
}

/// Drags the lowest crate by its front, for its pivot to go so far.
pub(super) fn drags_low(bench: &mut Bench, by: Vec3, held: Modifiers) {
    let [from, to] = [FRONT, FRONT + by].map(|place| in_window(bench, place));
    leads(bench, from, to, held);
    (bench.cx).simulate_mouse_up(to, MouseButton::Left, held);
    bench.cx.run_until_parked();
    bench.settle();
}

/// Takes what is seen at a point to another one, and holds it there.
pub(super) fn leads(bench: &mut Bench, from: Point<Pixels>, to: Point<Pixels>, held: Modifiers) {
    let cx = &mut bench.cx;
    cx.simulate_mouse_move(from, None, held);
    cx.simulate_mouse_down(from, MouseButton::Left, held);
    cx.run_until_parked();
    let half = point((from.x + to.x) / 2.0, (from.y + to.y) / 2.0);
    for at in [half, to] {
        cx.simulate_mouse_move(at, MouseButton::Left, held);
        cx.run_until_parked();
    }
}

#[track_caller]
pub(super) fn assert_there(bench: &Bench, name: &str, expected: Vec3) {
    let found = pivot(bench, name);
    assert!(
        found.distance(expected) < 0.01,
        "{name}: {found}, and not {expected}"
    );
}

/// What a text says of each piece, by the last step of its key.
pub(super) fn places(text: &str) -> Vec<(String, [f64; 3], f64)> {
    let of = |piece: &kassets_core::by_hand::Piece| {
        let name = piece.key.rsplit('/').next().unwrap().to_owned();
        match &piece.does {
            Does::Moves(moved) => (name, moved.at.unwrap(), moved.turn),
            Does::Adds(added) => (name, added.at.unwrap(), added.turn),
            Does::TakesAway { .. } => panic!("{name} is taken away: {text}"),
        }
    };
    read(text).unwrap().pieces.iter().map(of).collect()
}

pub(super) fn told(bench: &Bench) -> String {
    of_view(bench, |view| {
        view.told_by_hand().unwrap_or_default().to_owned()
    })
}

/// The parts that were put down of the crate, by their names.
pub(super) fn crates_put_down(bench: &Bench) -> Vec<String> {
    of_view(bench, |view| {
        let shown = view.shown().expect("a model");
        let parts = shown.read.as_ref().expect("read").model.parts.iter();
        let names = parts.map(|part| part.name.clone());
        names
            .filter(|name| name.starts_with("yard_crate_"))
            .collect()
    })
}

/// Chooses a model in the list of the bar, and waits for what becomes of it.
pub(super) fn chooses(bench: &mut Bench, file: &str) {
    bench.click("put-down-open");
    bench.click(&format!("put-down-{file}"));
    bench.wait("what becomes of it", |bench| {
        of_view(bench, ModelView::has_new_piece) || !told(bench).contains("is being made")
    });
    bench.settle();
}

#[gpui_kit::test]
fn what_stands_on_a_piece_goes_with_it(cx: &mut TestAppContext) {
    let (mut bench, folder) = piles(cx);
    let by = Vec3::new(0.0, 0.0, 1.7);
    drags_low(&mut bench, by, Modifiers::none());
    let pile = [("low", 0.0), ("middle", 0.8), ("high", 1.6)];
    for (name, height) in pile {
        assert_there(&bench, name, by.with_y(height));
    }
    assert_there(&bench, "other", Vec3::X * 3.0);
    let text = unsaved(&bench, &folder).expect("they moved");
    let names: Vec<String> = places(&text).into_iter().map(|(name, ..)| name).collect();
    assert_eq!(names, ["high", "low", "middle"], "{text}");

    // Around the same pivot, whatever turns it.
    bench.press("r");
    let text = unsaved(&bench, &folder).expect("they turned");
    let turned = places(&text);
    assert_eq!(turned.len(), 3);
    assert!(turned.iter().all(|(.., turn)| *turn == 15.0), "{text}");
    for (name, height) in pile {
        assert_there(&bench, name, by.with_y(height));
    }

    // Two pushes that go back leave nothing of the pile in the text.
    for _ in 0..2 {
        bench.press("ctrl-z");
    }
    assert_eq!(unsaved(&bench, &folder), None);
    bench.press("pageup");
    assert_there(&bench, "high", Vec3::Y * 1.7);
    bench.press("pagedown");
    assert_eq!(unsaved(&bench, &folder), None);
}

#[gpui_kit::test]
fn a_pile_that_is_dragged_is_one_step(cx: &mut TestAppContext) {
    let (mut bench, folder) = piles(cx);
    drags_low(&mut bench, Vec3::new(0.0, 0.0, 1.7), Modifiers::none());
    let moved = unsaved(&bench, &folder);
    assert!(moved.is_some());
    bench.press("ctrl-z");
    assert_eq!(unsaved(&bench, &folder), None);
    for (name, height) in [("low", 0.0), ("middle", 0.8), ("high", 1.6)] {
        assert_there(&bench, name, Vec3::Y * height);
    }
    bench.press("ctrl-shift-z");
    assert_eq!(unsaved(&bench, &folder), moved);
    assert_there(&bench, "high", Vec3::new(0.0, 1.6, 1.7));
}

#[gpui_kit::test]
fn ctrl_takes_a_piece_alone(cx: &mut TestAppContext) {
    let (mut bench, folder) = piles(cx);
    let light = bench.looks().1;
    drags_low(&mut bench, Vec3::new(0.0, 0.0, 1.7), Modifiers::control());
    let text = unsaved(&bench, &folder).expect("it moved");
    let all = places(&text);
    assert!(all.len() == 1 && all[0].0 == "low", "{text}");
    assert_there(&bench, "middle", Vec3::Y * 0.8);
    assert_eq!(bench.looks().1, light);
    // What it leaves over nothing is said, and when it is taken away too.
    let hang = "middle and high stood on it, and now hang over nothing";
    assert_eq!(told(&bench), hang);
    bench.press("ctrl-z");
    bench.press("delete");
    assert_eq!(told(&bench), hang);
    assert_there(&bench, "middle", Vec3::Y * 0.8);
}

#[gpui_kit::test]
fn a_piece_lines_up_with_the_side_of_the_next(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    // Three pixels beside the row of the first crate, in front of it.
    let from = in_window(&bench, LID);
    let there = LID + Vec3::new(-1.5, 0.0, 1.4);
    let beside = in_window(&bench, there) + point(px(3.0), px(0.0));
    leads(&mut bench, from, beside, Modifiers::none());
    let lined = of_view(&bench, ModelView::lined_up);
    assert!(
        lined.len() == 1 && lined[0].starts_with("crate_1, ") && lined[0].ends_with(" mm"),
        "{lined:?}"
    );
    assert_eq!(pivot(&bench, "crate_2").x, -2.5);
    lets_go(&mut bench, beside);
    let text = unsaved(&bench, &folder).expect("it moved");
    assert_eq!(only_place(&text).0[0], -2.5);
    assert!(of_view(&bench, ModelView::lined_up).is_empty());
}

#[gpui_kit::test]
fn alt_leaves_a_piece_where_the_hand_is(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    let from = in_window(&bench, LID);
    let there = LID + Vec3::new(-1.5, 0.0, 1.4);
    let beside = in_window(&bench, there) + point(px(3.0), px(0.0));
    leads(&mut bench, from, beside, Modifiers::none());
    assert_eq!(pivot(&bench, "crate_2").x, -2.5);
    // In the middle of the drag.
    let cx = &mut bench.cx;
    cx.simulate_mouse_move(beside, MouseButton::Left, Modifiers::alt());
    cx.run_until_parked();
    let free = pivot(&bench, "crate_2").x;
    assert!(free != -2.5 && (free + 2.5).abs() < 0.1, "{free}");
    assert!(of_view(&bench, ModelView::lined_up).is_empty());
    lets_go(&mut bench, beside);
    let text = unsaved(&bench, &folder).expect("it moved");
    assert!((only_place(&text).0[0] - f64::from(free)).abs() < 1e-3);
}

#[gpui_kit::test]
fn a_model_is_put_down_on_another_one(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    chooses(&mut bench, "yard_crate.kasset");
    assert!(
        of_view(&bench, ModelView::has_new_piece),
        "{}",
        told(&bench)
    );
    let made = reading(&bench);
    let names = crates_put_down(&bench);
    let [name] = &names[..] else {
        panic!("one crate is put down");
    };
    // It follows the pointer without a button, and nothing is written yet.
    let on_it = Vec3::new(0.5, 0.8, 1.0);
    let at = in_window(&bench, on_it);
    bench.cx.simulate_mouse_move(at, None, Modifiers::none());
    bench.cx.run_until_parked();
    assert_there(&bench, name, on_it);
    assert_eq!(unsaved(&bench, &folder), None);

    presses_at(&mut bench, at);
    lets_go(&mut bench, at);
    let text = unsaved(&bench, &folder).expect("it is put down");
    assert!(text.contains("model = \"./yard_crate.kasset\""), "{text}");
    let all = places(&text);
    assert_eq!(all.len(), 1);
    assert_near(all[0].1, on_it);
    // What was seen under the pointer is what stays: no run comes after.
    bench.rests();
    assert_eq!(reading(&bench), made);
    assert_there(&bench, name, on_it);
    // The script is not written before it is asked.
    assert_eq!(
        fs::read_to_string(folder.join("yard.kasset")).unwrap(),
        YARD
    );
    bench.press("ctrl-z");
    assert_eq!(unsaved(&bench, &folder), None);
}

#[gpui_kit::test]
fn a_model_is_put_down_by_the_keys(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    chooses(&mut bench, "yard_crate.kasset");
    bench.press("escape");
    assert!(!of_view(&bench, ModelView::has_new_piece));
    assert_eq!(unsaved(&bench, &folder), None);
    bench.rests();
    assert!(crates_put_down(&bench).is_empty());

    chooses(&mut bench, "yard_crate.kasset");
    bench.press("enter");
    let text = unsaved(&bench, &folder).expect("it is put down");
    assert_eq!(places(&text).len(), 1);

    // Saved, with the line that the run had in memory only.
    bench.press("ctrl-s");
    let script = fs::read_to_string(folder.join("yard.kasset")).unwrap();
    assert!(
        script.contains("placed = \"./yard.placed.toml\","),
        "{script}"
    );
    bench.rests();
    assert_eq!(crates_put_down(&bench).len(), 1);
}

#[gpui_kit::test]
fn a_model_that_would_hold_itself_is_refused(cx: &mut TestAppContext) {
    let files = [
        ("yard.kasset", YARD),
        ("yard_crate.kasset", CRATE),
        ("yard_shed.kasset", SHED),
        ("yard_town.kasset", TOWN),
    ];
    let (mut bench, folder) = placing_in(&files, cx);
    let before = reading(&bench);
    chooses(&mut bench, "yard_town.kasset");
    assert_eq!(
        told(&bench),
        "yard.kasset is in yard_town.kasset already: it would hold itself"
    );
    assert_eq!(unsaved(&bench, &folder), None);
    assert_eq!(reading(&bench), before);
}

#[gpui_kit::test]
fn a_model_that_places_nothing_says_so(cx: &mut TestAppContext) {
    let asset = CRATE.replace("version = 1,", "version = 1, kind = 'asset',");
    let files = [("a_crate.kasset", &*asset), ("b_crate.kasset", CRATE)];
    let (mut bench, folder) = placing_in(&files, cx);
    chooses(&mut bench, "b_crate.kasset");
    assert_eq!(
        told(&bench),
        "a_crate.kasset says it is an asset, which places nothing"
    );
    assert_eq!(unsaved(&bench, &folder), None);
}

#[gpui_kit::test]
fn a_repeat_gives_each_its_key(cx: &mut TestAppContext) {
    let (mut bench, folder) = placing(cx);
    let at = in_window(&bench, LID);
    presses_at(&mut bench, at);
    lets_go(&mut bench, at);
    // Three more, with 100 mm between two of them.
    bench.click("repeat-z");
    let text = unsaved(&bench, &folder).expect("they are put down");
    let mut all = places(&text);
    all.sort_by(|one, other| one.1[2].total_cmp(&other.1[2]));
    let there: Vec<[f64; 3]> = all.iter().map(|(_, at, _)| *at).collect();
    assert_eq!(there, [1.9, 2.8, 3.7].map(|z| [-1.0, 0.0, z]), "{text}");
    let mut names: Vec<&String> = all.iter().map(|(name, ..)| name).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), 3);
    bench.wait("the run", |bench| crates_put_down(bench).len() == 3);
    bench.rests();
    assert_there(&bench, &all[0].0, Vec3::new(-1.0, 0.0, 1.9));

    // All of it is one step.
    // The last one was chosen, and goes with it.
    bench.press("ctrl-z");
    assert_eq!(unsaved(&bench, &folder), None);
    bench.rests();
    presses_at(&mut bench, at);
    lets_go(&mut bench, at);
    // One more, against it.
    bench.press("ctrl-d");
    let text = unsaved(&bench, &folder).expect("one more");
    let all = places(&text);
    assert!(all.len() == 1 && all[0].1 == [-0.2, 0.0, 1.0], "{text}");
}
