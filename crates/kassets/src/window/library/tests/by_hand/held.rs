//! What a hand undoes of what holds a piece, said over the picture once it let go.

use super::several::picks_all;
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
    // A metre and more in front, on the slab: it meets nothing there. Behind, crate_3 is between the camera and
    // the place, and the crate would come before it.
    drags_second(&mut bench, SECOND + Vec3::Z * 1.5);
    let all = met(&bench);
    let [said] = &all[..] else { panic!("{all:?}") };
    let what = "the fixing \"strap\" is left out, as a hand moved \"crate_2\": it is 1.";
    assert!(said.starts_with(what), "{said}");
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
    drags_second(&mut bench, SECOND + Vec3::Z * 1.5);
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
    drags_second(&mut bench, SECOND + Vec3::Z * 1.5);
    let all = of_view(&bench, ModelView::met_by_hand);
    let [said] = &all[..] else { panic!("{all:?}") };
    let far = format!("{holds}, {}", sentence(said));
    assert_eq!(bench.label(line), far);
    assert_eq!(bench.label("fixings"), "Fixings, 1, 1 left out");
    bench.press("ctrl-z");
    assert_eq!(bench.label(line), holds);
    assert_eq!(bench.label("fixings"), "Fixings, 1");

    // The last run has no word of this one, and it is over the picture too.
    bench.press("delete");
    let why = "The fixing \"strap\" is left out: a hand took \"crate_2\" away.";
    assert_eq!(bench.label(line), format!("{holds}, {why}"));
    let all = of_view(&bench, ModelView::met_by_hand);
    let [said] = &all[..] else { panic!("{all:?}") };
    assert_eq!(sentence(said), why);
    assert!(bench.label("met").starts_with(&**said));
    assert!(!bench.sees("met-right"));
    assert_eq!(bench.label("fixings"), "Fixings, 1, 1 left out");
    // Out of the mode too: the piece is still away.
    bench.press("g");
    assert_eq!(bench.label("fixings"), "Fixings, 1, 1 left out");
    bench.press("g");
    bench.press("ctrl-z");
    assert_eq!(bench.label(line), holds);
    assert!(of_view(&bench, ModelView::met_by_hand).is_empty());
    assert_eq!(reading(&bench), before);
}

/// The words over the picture, and those of the line of this fixing.
fn said_of(bench: &mut Bench, line: &str) -> (Vec<String>, String) {
    let met = of_view(bench, ModelView::met_by_hand);
    (met, bench.label(line))
}

#[gpui_kit::test]
fn what_a_hand_took_away_is_still_said_after_the_run(cx: &mut TestAppContext) {
    let (mut bench, folder) = yard_that_holds(STRAP, cx);
    picks_all(&mut bench, &["yard/crate_2"]);
    bench.press("delete");
    let (met, _) = said_of(&mut bench, "fixing-yard/strap");
    let what = "the fixing \"strap\" is left out: a hand took \"crate_2\" away";
    assert_eq!(met, [what]);
    bench.press("ctrl-s");
    runs_again(&mut bench, &folder.join("yard.kasset"));
    let (met, line) = said_of(&mut bench, "fixing-yard/strap");
    assert_eq!(met, [what]);
    assert!(line.ends_with(&sentence(what)), "{line}");
}

/// The place that a text gives in a mirror goes the other way in the model.
#[gpui_kit::test]
fn a_strapped_piece_in_a_mirror_is_followed_before_the_next_run(cx: &mut TestAppContext) {
    let mirrored = "table.insert(things, ka.part('mirrored', {
crate:make():move(2, 0, -1.5):named('two'),
ka.part('post', { ka.box(0.1, 0.4, 0.1):move(2.45, 0.2, -1.5) }),
ka.point('strap'):move(2.4, 0.2, -1.5):holds('two', 'post'),
}):mirror('x'))";
    let (mut bench, folder) = yard_that_holds(mirrored, cx);
    let line = "fixing-yard/mirrored/strap";
    let (met, holds) = said_of(&mut bench, line);
    assert!(met.is_empty(), "{met:?}");
    assert!(holds.ends_with("post"), "{holds}");

    // Over the post and a little beyond it, by its lid.
    let lid = Vec3::new(-2.0, 0.8, -1.5);
    let ends = [lid, lid - Vec3::X].map(|place| in_window(&bench, place));
    let eye = (bench.library).read_with(&bench.cx, |library, cx| {
        let view = library.view.read(cx);
        view.pose.seen(cx.background_executor().now()).0.eye()
    });
    eprintln!(
        "mirror: eye {eye}, ends {ends:?}, chosen {:?}",
        of_view(&bench, |view| view.parts.chosen().to_vec())
    );
    presses_at(&mut bench, ends[0]);
    eprintln!(
        "mirror: pressed, two at {}, chosen {:?}",
        pivot(&bench, "two"),
        of_view(&bench, |view| view.parts.chosen().to_vec())
    );
    goes_to(
        &mut bench,
        point((ends[0].x + ends[1].x) / 2.0, (ends[0].y + ends[1].y) / 2.0),
    );
    eprintln!("mirror: middle, two at {}", pivot(&bench, "two"));
    goes_to(&mut bench, ends[1]);
    eprintln!("mirror: end, two at {}", pivot(&bench, "two"));
    lets_go(&mut bench, ends[1]);
    let two = pivot(&bench, "two");
    assert!(two.distance(Vec3::new(-3.0, 0.0, -1.5)) < 0.15, "{two}");
    let (met, far) = said_of(&mut bench, line);
    let [said] = &met[..] else { panic!("{met:?}") };
    let metres = said
        .split_once(": it is ")
        .and_then(|(_, it)| it.split_once(" m from"));
    let metres: f64 = metres.expect("how far it is").0.parse().unwrap();
    assert!((0.05..0.35).contains(&metres), "{said}");
    assert_eq!(far, format!("{holds}, {}", sentence(said)));

    // What was said before the run is what it says.
    bench.press("ctrl-s");
    runs_again(&mut bench, &folder.join("yard.kasset"));
    assert_eq!(said_of(&mut bench, line), (met, far));
}

#[gpui_kit::test]
fn a_fixing_that_a_hand_took_whole_has_no_mark(cx: &mut TestAppContext) {
    let foot = "table.insert(things, ka.point('foot'):move(-1, 0, 1):anchors('crate_2'))";
    let hook = "table.insert(things, ka.point('hook'):move(0.5, 0, 1):holds('crate_3', 'slab'))";
    let (mut bench, _) = yard_that_holds(&format!("{foot}\n{hook}"), cx);
    eprintln!(
        "listed {:?}, marks {}, chosen {:?}",
        of_view(&bench, ModelView::fixings_listed),
        of_view(&bench, |view| view.marks().points.len()),
        of_view(&bench, |view| view.parts.chosen().to_vec()),
    );
    let marks = |bench: &Bench| {
        of_view(bench, |view| {
            let points = view.marks().points.iter();
            points.filter(|point| point.is_held).count()
        })
    };
    assert_eq!((marks(&bench), &*bench.label("fixings")), (2, "Fixings, 2"));
    // The point is still in the yard, and holds nothing.
    picks_all(&mut bench, &["yard/crate_2"]);
    bench.press("delete");
    assert_eq!((marks(&bench), &*bench.label("fixings")), (1, "Fixings, 1"));
    bench.press("ctrl-z");
    assert_eq!((marks(&bench), &*bench.label("fixings")), (2, "Fixings, 2"));
}

/// Another piece is dragged once something was found of the first.
#[gpui_kit::test]
fn a_drag_goes_through_the_fixings_once(cx: &mut TestAppContext) {
    let (mut bench, _) = yard_that_holds(STRAP, cx);
    drags_second(&mut bench, SECOND + Vec3::Z * 1.5);
    let far = bench.label("fixing-yard/strap");
    let times = |bench: &Bench| of_view(bench, ModelView::times_followed);
    let before = times(&bench);
    let lid = LID + Vec3::X * 1.5;
    let from = in_window(&bench, lid);
    presses_at(&mut bench, from);
    let mut to = from;
    for step in 1..=6 {
        to = in_window(&bench, lid + Vec3::Z * 0.2 * step as f32);
        goes_to(&mut bench, to);
        bench.pass(16);
    }
    assert!(pivot(&bench, "crate_3").z > 2.0);
    assert_eq!(times(&bench), before + 1);
    lets_go(&mut bench, to);
    // What is said of the other one stays. The panel is of crate_3 since the press, which holds nothing.
    picks_all(&mut bench, &["yard/crate_2"]);
    assert_eq!(bench.label("fixing-yard/strap"), far);
}
