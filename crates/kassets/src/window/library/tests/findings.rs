//! What there is to know about a model of a folder: from a script to its line, and gone once it is put
//! right, by whatever does it.

use kassets_core::Role;
use kassets_core::changes::{LayerChange, Said, Setting, Target, Worn};

use super::again::{came, paint};
use super::by_hand::of_view;
use super::scripts::trusted;
use super::*;
use crate::window::trials::{Change, Way};

/// A stool whose two legs have one name: only their order tells them apart.
const STOOL: &str = "\
local function leg(x)
return ka.part('leg', { ka.box(0.1, 0.8, 0.1):move(x, 0.4, 0) })
end
return ka.model({ version = 1, make = function()
return ka.part('stool', {
ka.part('top', { ka.box(1, 0.1, 1):move(0, 0.85, 0) }),
leg(-0.4),
leg(0.4) })
end })
";
const SAME_NAME: &str = "finding-SameName";
/// The first of them, among the parts of the model.
const FIRST_LEG: usize = 2;

/// In its tab, where there is room for its panel.
fn stool(cx: &mut TestAppContext) -> (Bench, PathBuf) {
    let (mut bench, folder) = trusted(&[("a.kasset", STOOL)], cx);
    bench.wait("the model", |bench| bench.draws() > 0);
    bench.settle();
    bench.press("enter");
    assert!(bench.sees("parts-panel"));
    (bench, folder)
}

/// The plate without its picture, nor any normal.
fn bare_plate(cx: &mut TestAppContext) -> (Bench, PathBuf) {
    let mut bench = bench(cx);
    bench.calm(true);
    let folder = plate(&bench);
    bench.open(&folder);
    bench.wait("the picture", |bench| bench.draws() > 0);
    bench.settle();
    bench.press("enter");
    assert!(bench.sees("parts-panel"));
    assert!(bench.sees("findings"), "the missing picture is not said");
    assert_eq!(bench.label("findings"), "2 things to know");
    (bench, folder)
}

#[gpui_kit::test]
fn a_finding_of_a_script_goes_to_its_line(cx: &mut TestAppContext) {
    let (mut bench, _) = stool(cx);
    assert!(bench.sees("findings"), "the two legs are not said");
    assert!(!bench.is_on_script());
    bench.click("findings");
    bench.click(SAME_NAME);
    assert!(bench.is_on_script());
    let pieces = bench.chosen_pieces();
    let parts: Vec<usize> = pieces.iter().map(|piece| piece.part).collect();
    assert_eq!(parts, [FIRST_LEG]);
    // Where the part is made, which the line that calls it is marked with.
    assert_eq!(bench.place().0, 2);
    let led = bench
        .library
        .read_with(&bench.cx, |library, cx| library.view.read(cx).led());
    assert_eq!(led, [2, 7]);
    // The list is still there, over the text.
    assert!(bench.sees(SAME_NAME));
}

#[gpui_kit::test]
fn a_finding_leaves_once_it_is_put_right(cx: &mut TestAppContext) {
    let (mut bench, folder) = stool(cx);
    assert!(bench.sees("findings"), "the two legs are not said");
    bench.click("findings");
    let before = bench.reading();
    // It is still wrong, and what is said of it stays until the next model is there.
    bench.save(&folder.join("a.kasset"), &STOOL.replace("0.85", "0.9"));
    assert!(bench.reading() == before && bench.sees(SAME_NAME));
    bench.wait_for_another(before);
    assert!(bench.sees(SAME_NAME));

    let before = bench.reading();
    let right = STOOL.replace("leg(0.4) }", "leg(0.4):named('other') }");
    bench.save(&folder.join("a.kasset"), &right);
    bench.wait_for_another(before);
    assert!(bench.sees("parts-panel"));
    assert!(!bench.sees("findings") && !bench.sees(SAME_NAME));
}

#[gpui_kit::test]
fn a_texture_that_comes_back_takes_its_finding_away(cx: &mut TestAppContext) {
    let (mut bench, folder) = bare_plate(cx);
    let before = bench.reading();
    let picture = folder.join("maps/paint.png");
    paint(&picture, [20, 250, 20]);
    bench.changed(&came(&picture));
    bench.wait_for_another(before);
    assert_eq!(bench.label("findings"), "1 thing to know");
}

#[gpui_kit::test]
fn a_texture_that_comes_back_is_not_missing_before_the_judgement(cx: &mut TestAppContext) {
    let (mut bench, folder) = bare_plate(cx);
    bench.click("findings");
    assert!(bench.sees("finding-NotFound"));
    let before = bench.reading();
    let picture = folder.join("maps/paint.png");
    paint(&picture, [20, 250, 20]);
    bench.holds_judgement(true);
    bench.changed(&came(&picture));
    bench.wait_for_another(before);
    assert_eq!(bench.mark("plate"), None);
    assert_eq!(of_view(&bench, ModelView::to_know), 1);
    assert!(!bench.sees("finding-NotFound"));
}

#[gpui_kit::test]
fn a_missing_texture_is_not_said_of_the_one_that_took_its_rank(cx: &mut TestAppContext) {
    let (mut bench, folder) = bare_plate(cx);
    bench.click("findings");
    let said = "The texture \"paint.png\" is left out";
    assert_eq!(bench.label("finding-NotFound"), said);
    let before = bench.reading();
    bench.holds_judgement(true);
    let other = NO_PICTURE.replace("paint.png", "other.png");
    bench.save(&folder.join("plate.gltf"), &other);
    bench.wait_for_another(before);
    assert_eq!(of_view(&bench, ModelView::to_know), 1);
    assert!(!bench.sees("finding-NotFound"));

    // It is missing too, which is said once it is judged.
    bench.holds_judgement(false);
    bench.wait("the other texture", |bench| {
        of_view(bench, ModelView::to_know) == 2
    });
    bench.settle();
    let said = "The texture \"other.png\" is left out";
    assert_eq!(bench.label("finding-NotFound"), said);
}

#[gpui_kit::test]
fn a_texture_given_to_a_part_takes_its_finding_away(cx: &mut TestAppContext) {
    let (mut bench, folder) = bare_plate(cx);
    paint(&folder.join("other.png"), [20, 20, 250]);
    let files = BTreeMap::from([(Role::Colour, PathBuf::from("other.png"))]);
    let texture = Setting::Texture(Said::To(Worn::inside(&files).unwrap()));
    let view = bench.read(|library| library.view.clone());
    view.update(&mut bench.cx, |view, cx| {
        let change = Change::Done(LayerChange::Setting(texture));
        view.trials.change(change, None, || vec![Target::Model]);
        cx.notify();
    });
    bench.settle();
    assert_eq!(bench.label("findings"), "1 thing to know");

    // It is a trial: taken back, the picture is missing again.
    view.update(&mut bench.cx, |view, cx| {
        assert!(view.trials.travel(Way::Undo).is_some());
        cx.notify();
    });
    bench.settle();
    assert_eq!(bench.label("findings"), "2 things to know");
}
