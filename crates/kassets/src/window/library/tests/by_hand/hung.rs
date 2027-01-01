//! What a hand undoes of what holds a piece up: that it does not hang there any more is said, and not that it
//! touches nothing.

use super::several::picks_all;
use super::*;
use crate::window::said::headed;

/// A lamp on a cord from a bracket, 2 m over the slab, away from the crates and from the shed.
const LAMP: &str = "\
table.insert(things, ka.part('bracket', { ka.box(0.1, 0.1, 0.1):move(1, 3.05, -2) }))
table.insert(things, ka.part('cord', { ka.rope({ { 1, 3, -2 }, { 1, 2.8, -2 } }, { width = 0.01 }) }))
table.insert(things, crate:make():move(1, 2, -2):named('lamp_1'))
table.insert(things, ka.point('hook'):move(1, 3, -2):holds('bracket', 'cord'))
table.insert(things, ka.point('tie'):move(1, 2.8, -2):holds('lamp_1', 'cord'))";

/// The line that ties the lamp to its cord.
const TIE: &str = "table.insert(things, ka.point('tie'):move(1, 2.8, -2):holds('lamp_1', 'cord'))";

/// The lamp put 0.5 m aside, in the air, and on the slab.
const ASIDE: &str = "version = 1\n\n[[placed]]\nkey = \"yard/lamp_1\"\nat = [1.5, 2, -2]\n";
const DOWN: &str = "version = 1\n\n[[placed]]\nkey = \"yard/lamp_1\"\nat = [1, 0, -1]\n";

const LEFT_OUT: &str = "the fixing \"tie\" is left out, as a hand moved \"lamp_1\"";
/// Where it hangs, at the end of that sentence.
const THERE: &str = ". It touches nothing there: ";

/// The yard with these lines more, whose script asks for these places when there are some, in the mode.
fn yard_of_lamp(more: &str, places: Option<&str>, cx: &mut TestAppContext) -> (Bench, PathBuf) {
    let end = "return ka.part('yard', things)";
    let mut yard = YARD.replace(end, &format!("{more}\n{end}"));
    if places.is_some() {
        let asking = "version = 1,\nplaced = './yard.placed.toml',\n";
        yard = yard.replace("version = 1,\n", asking);
    }
    let mut files = vec![
        ("yard.kasset", &*yard),
        ("yard_crate.kasset", CRATE),
        ("yard_shed.kasset", SHED),
        ("kassets.toml", "[modules]\ndestruction = true\n"),
    ];
    files.extend(places.map(|places| ("yard.placed.toml", places)));
    let (mut bench, folder) = trusted(&files, cx);
    bench.wait("the yard", |bench| bench.shown().as_deref() == Some("yard"));
    bench.resize(1500.0, 1200.0);
    bench.press("enter");
    bench.rests();
    enters(&mut bench);
    (bench, folder)
}

/// Lets time go by until all is looked at: what is then said of the pieces.
#[track_caller]
fn said(bench: &mut Bench) -> Vec<String> {
    let start = Instant::now();
    while !of_view(bench, ModelView::is_met_known) {
        let met = of_view(bench, ModelView::met_by_hand);
        assert!(start.elapsed() < Duration::from_secs(60), "{met:?}");
        thread::sleep(Duration::from_millis(5));
        bench.library.update(&mut bench.cx, Library::woken);
        bench.settle();
    }
    of_view(bench, ModelView::met_by_hand)
}

/// A click on the lamp, then five pushes of 0.1 m by the keys: it stays in the air, beside its cord.
fn pushes_the_lamp_aside(bench: &mut Bench) {
    let at = in_window(bench, Vec3::new(1.0, 2.4, -2.0));
    presses_at(bench, at);
    lets_go(bench, at);
    for _ in 0..5 {
        bench.press("right");
    }
}

#[gpui_kit::test]
fn a_lamp_on_its_hook_moved_aside_is_said_to_hang_no_more(cx: &mut TestAppContext) {
    let (mut bench, _) = yard_of_lamp(LAMP, None, cx);
    pushes_the_lamp_aside(&mut bench);
    let met = said(&mut bench);
    let [fixing] = &met[..] else {
        panic!("{met:?}")
    };
    assert!(fixing.starts_with(LEFT_OUT), "{fixing}");
    assert!(fixing.contains(THERE), "{fixing}");
    let line = bench.label("met");
    assert!(line.starts_with(&headed(fixing)), "{line}");
    assert!(!line.contains("more to know"), "{line}");
}

#[gpui_kit::test]
fn a_crate_that_was_strapped_and_is_put_on_the_ground_is_said_of_its_strap_only(
    cx: &mut TestAppContext,
) {
    let (mut bench, _) = yard_of_lamp(LAMP, Some(DOWN), cx);
    let met = said(&mut bench);
    let [fixing] = &met[..] else {
        panic!("{met:?}")
    };
    assert!(fixing.starts_with(LEFT_OUT), "{fixing}");
    assert!(!fixing.contains("touches nothing"), "{fixing}");
}

#[gpui_kit::test]
fn one_in_the_air_whose_strap_is_taken_out_of_the_script_touches_nothing(cx: &mut TestAppContext) {
    let (mut bench, _) = yard_of_lamp(LAMP, Some(ASIDE), cx);
    let met = said(&mut bench);
    let [fixing] = &met[..] else {
        panic!("{met:?}")
    };
    assert!(fixing.starts_with(LEFT_OUT), "{fixing}");
    assert!(fixing.contains(THERE), "{fixing}");

    let (mut bench, _) = yard_of_lamp(&LAMP.replace(TIE, ""), Some(ASIDE), cx);
    let met = said(&mut bench);
    let [hangs] = &met[..] else { panic!("{met:?}") };
    assert!(hangs.starts_with("lamp_1 touches nothing"), "{hangs}");
}

/// What the rope says of its end agrees with what `Fixings` says, before the places are saved.
#[gpui_kit::test]
fn a_rope_says_what_it_was_tied_to_once_a_hand_undid_it(cx: &mut TestAppContext) {
    let (mut bench, _) = yard_of_lamp(LAMP, None, cx);
    pushes_the_lamp_aside(&mut bench);
    said(&mut bench);
    picks_all(&mut bench, &["yard/cord"]);
    // What holds the cord is looked for once its sections are open.
    let start = Instant::now();
    while !bench.sees("rope-tie-1") {
        assert!(start.elapsed() < Duration::from_secs(60), "its ties");
        thread::sleep(Duration::from_millis(5));
        bench.settle();
    }
    let line = bench.label("fixing-yard/tie");
    assert!(line.contains("is left out, as a hand moved"), "{line}");
    let hook = bench.label("rope-tie-0");
    assert!(hook.starts_with("Tied to bracket, at "), "{hook}");
    let tie = bench.label("rope-tie-1");
    assert!(tie.starts_with("Was tied to lamp_1, at "), "{tie}");
    // Given back, one push at a time, it holds again.
    for _ in 0..5 {
        bench.press("ctrl-z");
    }
    bench.settle();
    let tie = bench.label("rope-tie-1");
    assert!(tie.starts_with("Tied to lamp_1, at "), "{tie}");
}

/// Once the lamp is pushed aside and let go, the cord is chosen: what holds it is looked for once its sections are open.
fn chooses_the_cord(bench: &mut Bench) {
    pushes_the_lamp_aside(bench);
    said(bench);
    picks_all(bench, &["yard/cord"]);
    let start = Instant::now();
    while !bench.sees("rope-tie-1") {
        assert!(start.elapsed() < Duration::from_secs(60), "its ties");
        thread::sleep(Duration::from_millis(5));
        bench.settle();
    }
}

#[gpui_kit::test]
fn a_tie_undone_by_a_hand_is_said_so_before_it_is_saved(cx: &mut TestAppContext) {
    let (mut bench, _) = yard_of_lamp(LAMP, None, cx);
    chooses_the_cord(&mut bench);
    // The title says it too, in the words of the title of `Fixings`.
    assert_eq!(bench.label("rope-tied"), "Tied to, 1 left out");
    let tie = bench.label("rope-tie-1");
    assert!(tie.starts_with("Was tied to lamp_1, at "), "{tie}");
    for _ in 0..5 {
        bench.press("ctrl-z");
    }
    bench.settle();
    assert_eq!(bench.label("rope-tied"), "Tied to");
}

#[gpui_kit::test]
fn a_tie_undone_is_said_so_with_fixings_folded(cx: &mut TestAppContext) {
    let (mut bench, _) = yard_of_lamp(LAMP, None, cx);
    chooses_the_cord(&mut bench);
    bench.click("fixings");
    assert!(!bench.sees("fixing-yard/tie"));
    bench.settle();
    assert_eq!(bench.label("rope-tied"), "Tied to, 1 left out");
    let tie = bench.label("rope-tie-1");
    assert!(tie.starts_with("Was tied to lamp_1, at "), "{tie}");
    // The rope follows the hand without the list: given back, it holds again.
    for _ in 0..5 {
        bench.press("ctrl-z");
    }
    bench.settle();
    assert_eq!(bench.label("rope-tied"), "Tied to");
    let tie = bench.label("rope-tie-1");
    assert!(tie.starts_with("Tied to lamp_1, at "), "{tie}");
}
