//! What a hand undoes of what holds a piece, said over the picture once it let go.

use super::*;

/// The yard, whose second crate is strapped to the slab under its middle.
fn strapped(cx: &mut TestAppContext) -> (Bench, PathBuf) {
    let strap = "table.insert(things, ka.point('strap'):move(-1, 0, 1):holds('crate_2', 'slab'))
return ka.part('yard', things)";
    let yard = YARD.replace("return ka.part('yard', things)", strap);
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
    let (mut bench, _) = strapped(cx);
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
