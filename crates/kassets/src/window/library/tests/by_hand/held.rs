//! What a hand undoes of what holds a piece, said over the picture once it let go.

use super::*;
use crate::window::said::sentence;

/// The second crate is strapped to the slab under its middle.
const STRAP: &str =
    "table.insert(things, ka.point('strap'):move(-1, 0, 1):holds('crate_2', 'slab'))";

/// The second crate is held four thousand times to boxes that are under the slab, a thousand of them, one in the other: no
/// tree spares a ray any of them.
const CROWD: &str = "\
local boxes = {}
for i = 1, 1000 do
local side = 0.1 + i / 5000
boxes[i] = ka.box(side, side, side)
end
table.insert(things, ka.part('stack', boxes):move(0, -0.4, 0))
for i = 1, 4000 do
table.insert(things, ka.point('pin_' .. i):move(0, -0.4, 0):holds('crate_2', 'stack'))
end";

/// The yard with these lines more, in the mode.
fn yard_that_holds(more: &str, cx: &mut TestAppContext) -> (Bench, PathBuf) {
    let end = "return ka.part('yard', things)";
    let yard = YARD.replace(end, &format!("{more}\n{end}"));
    let files = [
        ("yard.kasset", &*yard),
        ("yard_crate.kasset", CRATE),
        ("yard_shed.kasset", SHED),
        ("kassets.toml", "[modules]\ndestruction = true\n"),
    ];
    let (mut bench, folder) = trusted(&files, cx);
    bench.wait("the yard", |bench| bench.shown().as_deref() == Some("yard"));
    bench.resize(1500.0, 1200.0);
    bench.press("enter");
    bench.rests();
    enters(&mut bench);
    (bench, folder)
}

#[gpui_kit::test]
fn a_piece_put_too_far_from_its_fixing_is_said_once_it_is_let_go(cx: &mut TestAppContext) {
    let (mut bench, _) = yard_that_holds(STRAP, cx);
    let met = |bench: &Bench| of_view(bench, ModelView::met_by_hand);
    assert!(met(&bench).is_empty());
    // A metre and more behind, on the slab: it meets nothing there.
    drags_second(&mut bench, SECOND - Vec3::Z * 1.5);
    let all = met(&bench);
    let [said] = &all[..] else { panic!("{all:?}") };
    assert!(said.starts_with("the fixing \"strap\" is 1.") && said.contains("\"crate_2\""));
    assert!(bench.label("met").starts_with(&**said));
    // Nothing makes it right but another place.
    assert!(!bench.sees("met-right"));
    bench.press("ctrl-z");
    assert!(met(&bench).is_empty() && !bench.sees("met"));
}

/// To say nothing would be to say that all still hold.
#[gpui_kit::test]
fn fixings_that_take_too_long_are_said_once_the_piece_is_let_go(cx: &mut TestAppContext) {
    let (mut bench, _) = yard_that_holds(CROWD, cx);
    drags_second(&mut bench, SECOND - Vec3::Z * 1.5);
    let all = of_view(&bench, ModelView::met_by_hand);
    let [said] = &all[..] else { panic!("{all:?}") };
    let why = "its 4,000 fixings are not looked at, as that takes too long";
    assert!(said.starts_with(why), "{said}");
    assert!(bench.label("met").starts_with(&**said));
}

#[gpui_kit::test]
fn the_fixings_follow_a_hand_before_the_next_run(cx: &mut TestAppContext) {
    let (mut bench, _) = yard_that_holds(STRAP, cx);
    let before = reading(&bench);
    let line = "fixing-yard/strap";
    let holds = "strap, crate_2, slab";
    assert_eq!(bench.label(line), holds);
    assert_eq!(bench.label("fixings"), "Fixings, 1");

    // Its line says what is over the picture. What the loader has is not taken yet: nothing ran again.
    drags_second(&mut bench, SECOND - Vec3::Z * 1.5);
    let all = of_view(&bench, ModelView::met_by_hand);
    let [said] = &all[..] else { panic!("{all:?}") };
    let far = format!("{holds}, {}", sentence(said));
    assert_eq!(bench.label(line), far);
    assert_eq!(bench.label("fixings"), "Fixings, 1, 1 holds nothing");
    bench.press("ctrl-z");
    assert_eq!(bench.label(line), holds);
    assert_eq!(bench.label("fixings"), "Fixings, 1");

    // Neither what is over the picture nor the last run has a word of this one.
    bench.press("delete");
    let why = "The fixing \"strap\" is left out: a hand took \"crate_2\" away.";
    assert_eq!(bench.label(line), format!("{holds}, {why}"));
    assert_eq!(bench.label("fixings"), "Fixings, 1, 1 left out");
    // Out of the mode too: the piece is still away.
    bench.press("g");
    assert_eq!(bench.label("fixings"), "Fixings, 1, 1 left out");
    bench.press("g");
    bench.press("ctrl-z");
    assert_eq!(bench.label(line), holds);
    assert_eq!(reading(&bench), before);
}
